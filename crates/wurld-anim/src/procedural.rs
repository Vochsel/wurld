//! Motion and figures that need no recorded data: a humanoid skeleton, a
//! jointed mannequin to hang on it, and walk, run, idle and breathing clips
//! made from a few numbers.
//!
//! The cycles work on any skeleton whose joints have the usual roles (see
//! [`crate::retarget::role`]), whatever its joint axes: a pose is described
//! as bends in the figure's own directions (X to its left, Y up, Z forward)
//! and converted to local rotations. Feet are placed with IK on a path that
//! stays still on the ground while the foot is down, so a cycle played at its
//! own speed does not slide.

use crate::clip::{BAKE_FPS, bake};
use crate::ik::solve_limb;
use crate::pose::{rest_pose, set_world_rotation, world_transforms};
use crate::skin::{BONE_INDEX, BONE_WEIGHT};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use wurld_core::math::{cos, sin, smoothstep};
use wurld_core::{Clip, Geometry, Joint, Pose, Quat, Skeleton, Trs, Vec3, Vec4, names};

/// A humanoid skeleton `height` metres tall, standing in a T-pose at the
/// origin and facing +Z. Its 22 joints are named by role: `hips`, `spine`,
/// `spine1`, `spine2`, `neck`, `head`, and `l_`/`r_` `thigh`, `calf`,
/// `foot`, `toe`, `clavicle`, `upper_arm`, `forearm`, `hand`. Every joint
/// rests unrotated, so local axes are world axes.
pub fn humanoid(height: f32) -> Skeleton {
    let h = height;
    let mut joints = Vec::new();
    let mut add = |name: &str, parent: Option<&str>, offset: Vec3| {
        let parent = parent.map(|p| {
            joints
                .iter()
                .position(|j: &Joint| j.name == p)
                .expect("parents come first") as u32
        });
        joints.push(Joint {
            name: name.to_owned(),
            parent,
            rest: Trs {
                translation: offset * h,
                ..Trs::IDENTITY
            },
        });
    };
    add("hips", None, Vec3::new(0.0, 0.53, 0.0));
    add("spine", Some("hips"), Vec3::new(0.0, 0.06, 0.0));
    add("spine1", Some("spine"), Vec3::new(0.0, 0.08, 0.0));
    add("spine2", Some("spine1"), Vec3::new(0.0, 0.08, 0.0));
    add("neck", Some("spine2"), Vec3::new(0.0, 0.1, 0.0));
    add("head", Some("neck"), Vec3::new(0.0, 0.05, 0.005));
    for (side, x) in [("l", 1.0), ("r", -1.0)] {
        let name = |part: &str| format!("{side}_{part}");
        add(&name("thigh"), Some("hips"), Vec3::new(0.05 * x, -0.03, 0.0));
        add(&name("calf"), Some(&name("thigh")), Vec3::new(0.0, -0.245, 0.0));
        add(&name("foot"), Some(&name("calf")), Vec3::new(0.0, -0.215, 0.0));
        add(&name("toe"), Some(&name("foot")), Vec3::new(0.0, -0.03, 0.075));
    }
    for (side, x) in [("l", 1.0), ("r", -1.0)] {
        let name = |part: &str| format!("{side}_{part}");
        add(&name("clavicle"), Some("spine2"), Vec3::new(0.02 * x, 0.07, 0.0));
        add(
            &name("upper_arm"),
            Some(&name("clavicle")),
            Vec3::new(0.085 * x, 0.0, 0.0),
        );
        add(
            &name("forearm"),
            Some(&name("upper_arm")),
            Vec3::new(0.155 * x, 0.0, 0.0),
        );
        add(&name("hand"), Some(&name("forearm")), Vec3::new(0.14 * x, 0.0, 0.0));
    }
    Skeleton { joints }
}

/// A skeleton seen through its roles, with the measurements the cycles need.
pub struct Figure<'a> {
    pub skeleton: &'a Skeleton,
    pub roles: BTreeMap<&'static str, usize>,
    pub rest_positions: Vec<Vec3>,
    pub rest_rotations: Vec<Quat>,
}

/// One leg of a [`Figure`].
#[derive(Clone, Copy, Debug)]
struct Leg {
    foot: usize,
    toe: Option<usize>,
    /// The hip joint relative to the hips joint, at rest.
    hip_offset: Vec3,
    /// Thigh plus calf.
    length: f32,
    /// Height of the ankle above the floor at rest.
    ankle: f32,
    /// Distance from the ankle forward to the ball of the foot.
    ball: f32,
    /// Where the ankle rests, sideways from the middle.
    x: f32,
}

impl<'a> Figure<'a> {
    /// Fails if the skeleton has no hips or legs to walk on.
    pub fn new(skeleton: &'a Skeleton) -> Result<Self, String> {
        let roles = crate::retarget::roles(skeleton);
        for needed in ["hips", "l_thigh", "l_calf", "l_foot", "r_thigh", "r_calf", "r_foot"] {
            if !roles.contains_key(needed) {
                return Err(format!(
                    "the skeleton has no joint for `{needed}`; procedural motion needs hips and two legs"
                ));
            }
        }
        let (rest_positions, rest_rotations) = world_transforms(skeleton, &rest_pose(skeleton));
        Ok(Self {
            skeleton,
            roles,
            rest_positions,
            rest_rotations,
        })
    }

    fn leg(&self, side: &str) -> Leg {
        let joint = |part: &str| self.roles.get(format!("{side}_{part}").as_str()).copied();
        let (thigh, calf, foot) = (
            joint("thigh").expect("checked"),
            joint("calf").expect("checked"),
            joint("foot").expect("checked"),
        );
        let p = &self.rest_positions;
        let floor = self.floor();
        let toe = joint("toe");
        Leg {
            foot,
            toe,
            hip_offset: p[thigh] - p[self.roles["hips"]],
            length: p[thigh].distance(p[calf]) + p[calf].distance(p[foot]),
            ankle: (p[foot].y - floor).max(0.01),
            ball: toe.map_or(p[foot].y - floor, |t| (p[t].z - p[foot].z).abs()).max(0.03),
            x: p[foot].x,
        }
    }

    /// The height of the floor the rest pose stands on.
    pub fn floor(&self) -> f32 {
        let lowest = self.rest_positions.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        // Toe joints sit a little above the sole; a figure built at the
        // origin stands on y = 0.
        if (0.0..0.1).contains(&lowest) { 0.0 } else { lowest }
    }

    /// Height of the figure from the floor to the head joint, the scale that
    /// stride lengths and sways are measured against.
    pub fn stature(&self) -> f32 {
        let top = self.roles.get("head").map_or_else(
            || self.rest_positions.iter().map(|p| p.y).fold(0.0, f32::max),
            |&h| self.rest_positions[h].y,
        );
        // The head joint of the humanoid is at 0.9 of its height.
        (top - self.floor()) / 0.9
    }

    /// A pose from bends. Each entry turns a joint, and everything below it,
    /// by a rotation given in the figure's directions as they were carried
    /// along by the joint's parent. `hips` moves the hips from their rest place.
    pub fn pose(&self, bends: &[(&str, Quat)], hips: Vec3) -> Pose {
        let mut pose = rest_pose(self.skeleton);
        let n = self.skeleton.joints.len();
        let mut bend = vec![Quat::IDENTITY; n];
        for (role, q) in bends {
            if let Some(&joint) = self.roles.get(role) {
                bend[joint] = *q;
            }
        }
        let (mut delta, mut world): (Vec<Quat>, Vec<Quat>) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for (i, joint) in self.skeleton.joints.iter().enumerate() {
            let parent = joint.parent.map(|p| p as usize);
            let d = parent.map_or(Quat::IDENTITY, |p| delta[p]) * bend[i];
            let w = (d * self.rest_rotations[i]).normalize();
            pose.local[i].rotation = match parent {
                Some(p) => (world[p].inverse() * w).normalize(),
                None => w,
            };
            delta.push(d);
            world.push(w);
        }
        let hips_joint = self.roles["hips"];
        let parent = self.skeleton.joints[hips_joint]
            .parent
            .map_or(Quat::IDENTITY, |p| world[p as usize]);
        pose.local[hips_joint].translation += parent.inverse() * hips;
        pose
    }

    /// Puts a foot's ankle at `target` (in figure space) with IK and pitches
    /// the foot by `pitch` radians, toes down for positive values. The toes
    /// stay flat on the floor when the heel lifts.
    fn place_foot(&self, pose: &mut Pose, leg: &Leg, target: Vec3, pitch: f32) {
        let (positions, _) = world_transforms(self.skeleton, pose);
        let hip = positions[self.skeleton.joints[self.skeleton.joints[leg.foot].parent.expect("a calf") as usize]
            .parent
            .expect("a thigh") as usize];
        let pole = (hip + target) * 0.5 + Vec3::Z * 1.5 + Vec3::X * leg.x.signum() * 0.1;
        solve_limb(self.skeleton, pose, leg.foot, target, Some(pole), 1.0);
        let (_, mut rotations) = world_transforms(self.skeleton, pose);
        let turned = Quat::from_rotation_x(pitch) * self.rest_rotations[leg.foot];
        set_world_rotation(self.skeleton, pose, &mut rotations, leg.foot, turned);
        if let Some(toe) = leg.toe {
            let flat = Quat::from_rotation_x(pitch.min(0.0)) * self.rest_rotations[toe];
            set_world_rotation(self.skeleton, pose, &mut rotations, toe, flat);
        }
    }
}

/// The numbers behind a walk or a run. [`WalkSettings`] and [`RunSettings`]
/// fill them in.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Gait {
    speed: f32,
    /// Ground covered by one full cycle (two steps), in metres.
    stride: f32,
    /// Fraction of the cycle a foot is on the ground. Below 0.5 there is a flight phase.
    duty: f32,
    /// How high the ankle lifts in the swing.
    lift: f32,
    /// Toe-up angle at heel strike and heel-up angle at toe-off, radians.
    strike: f32,
    push: f32,
    /// How far in front of the hip the foot lands, as a fraction of leg length.
    reach: f32,
    bounce: f32,
    sway: f32,
    /// Pelvis turn and tilt, radians.
    yaw: f32,
    roll: f32,
    lean: f32,
    arm_swing: f32,
    elbow: f32,
}

/// Settings for [`walk_clip`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkSettings {
    /// Metres per second.
    pub speed: f32,
    /// Ground covered by one cycle of two steps. 0 picks a natural length for the speed and the figure.
    pub stride: f32,
    /// Scales the swing of the arms; 0 holds them still.
    pub arm_swing: f32,
    /// Scales the rise and fall of the hips.
    pub bounce: f32,
    /// Scales the sideways sway and the turn of the hips: 0 is stiff, 2 is a swagger.
    pub sway: f32,
}

impl Default for WalkSettings {
    fn default() -> Self {
        Self {
            speed: 1.35,
            stride: 0.0,
            arm_swing: 1.0,
            bounce: 1.0,
            sway: 1.0,
        }
    }
}

/// Settings for [`run_clip`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RunSettings {
    /// Metres per second.
    pub speed: f32,
    /// Ground covered by one cycle of two steps. 0 picks a natural length.
    pub stride: f32,
    pub arm_swing: f32,
    pub bounce: f32,
}

impl Default for RunSettings {
    fn default() -> Self {
        Self {
            speed: 3.6,
            stride: 0.0,
            arm_swing: 1.0,
            bounce: 1.0,
        }
    }
}

/// A looping walk with root motion: after one play the hips have moved one
/// stride along +Z. Panics if the skeleton has no hips or legs; check with
/// [`Figure::new`] first.
pub fn walk_clip(skeleton: &Skeleton, settings: &WalkSettings) -> Clip {
    let figure = Figure::new(skeleton).expect("a skeleton with hips and legs");
    let scale = figure.stature() / 1.75;
    let speed = settings.speed.max(0.05);
    let pace = (speed / scale).min(2.2);
    let stride = if settings.stride > 0.0 {
        settings.stride
    } else {
        // The stride of the legacy walkers: longer at a brisker pace.
        (0.72 + 0.46 * pace.min(1.8)) * scale
    };
    let gait = Gait {
        speed,
        stride,
        duty: 0.62 - 0.03 * (pace - 1.3).clamp(-1.0, 1.0),
        lift: 0.07 * scale + 0.02 * pace * scale,
        strike: 0.3,
        push: 0.85,
        reach: 0.36,
        bounce: 0.012 * scale * settings.bounce,
        sway: 0.02 * scale * settings.sway,
        yaw: 0.09 * settings.sway.clamp(0.0, 3.0),
        roll: 0.05 * settings.sway.clamp(0.0, 3.0),
        lean: 0.02 + 0.025 * pace,
        arm_swing: 0.42 * settings.arm_swing * pace.clamp(0.4, 1.6) / 1.3,
        elbow: 0.25,
    };
    gait_clip(&figure, "walk", &gait)
}

/// A looping run with a flight phase, with root motion along +Z.
pub fn run_clip(skeleton: &Skeleton, settings: &RunSettings) -> Clip {
    let figure = Figure::new(skeleton).expect("a skeleton with hips and legs");
    let scale = figure.stature() / 1.75;
    let speed = settings.speed.max(1.0);
    let pace = speed / scale;
    let stride = if settings.stride > 0.0 {
        settings.stride
    } else {
        (1.2 + 0.4 * pace.min(7.0)) * scale
    };
    let gait = Gait {
        speed,
        stride,
        duty: (0.42 - 0.018 * pace).clamp(0.26, 0.4),
        lift: (0.2 + 0.03 * pace) * scale,
        strike: 0.08,
        push: 1.0,
        reach: 0.3,
        bounce: 0.04 * scale * settings.bounce,
        sway: 0.008 * scale,
        yaw: 0.14,
        roll: 0.04,
        lean: 0.1 + 0.02 * pace,
        arm_swing: 0.75 * settings.arm_swing,
        elbow: 1.5,
    };
    gait_clip(&figure, "run", &gait)
}

/// Where an ankle is, relative to the walking hips' place on the ground, and
/// the pitch of the foot, at phase `p` of its own cycle (0 is its heel strike).
fn foot_path(leg: &Leg, gait: &Gait, p: f32) -> (Vec3, f32) {
    // A rigid foot turned by `pitch` about a point `pivot` forward of the ankle on the sole.
    let rolled = |ground: f32, pivot: f32, pitch: f32| {
        let (s, c) = (sin(pitch), cos(pitch));
        Vec3::new(
            leg.x * 0.8,
            leg.ankle * c + pivot * s,
            ground + pivot + leg.ankle * s - pivot * c,
        )
    };
    let heel = -leg.ball * 0.45;
    let front = gait.reach * leg.length;
    let stance = |u: f32| {
        // The spot under the ankle slides back at the speed of travel: still on the ground.
        let ground = front - gait.stride * gait.duty * u;
        if u < 0.5 {
            let pitch = -gait.strike * (1.0 - smoothstep(0.0, 0.22, u));
            (rolled(ground, heel, pitch), pitch)
        } else {
            let pitch = gait.push * smoothstep(0.5, 1.0, u) * smoothstep(0.5, 1.0, u);
            (rolled(ground, leg.ball, pitch), pitch)
        }
    };
    if p < gait.duty {
        return stance(p / gait.duty);
    }
    let w = (p - gait.duty) / (1.0 - gait.duty);
    let ((from, push), (to, strike)) = (stance(1.0), stance(0.0));
    let ease = w * w * (3.0 - 2.0 * w);
    // The stance foot is carried back by the ground; the swing catches up.
    let mut at = from.lerp(to, ease);
    let arc = sin(PI * wurld_core::math::pow(w, 0.8));
    at.y += gait.lift * arc;
    let pitch = push + (strike - push) * smoothstep(0.0, 0.8, w) + 0.25 * arc * (1.0 - w);
    (at, pitch)
}

fn gait_clip(figure: &Figure, name: &str, gait: &Gait) -> Clip {
    let duration = gait.stride / gait.speed;
    let (left, right) = (figure.leg("l"), figure.leg("r"));
    let hips_rest = figure.rest_positions[figure.roles["hips"]];
    let floor = figure.floor();
    let pose_at = |time: f32| {
        let phase = time / duration;
        let turn = TAU * phase;
        let (lp, rp) = (phase.rem_euclid(1.0), (phase + 0.5).rem_euclid(1.0));
        let ((l_at, l_pitch), (r_at, r_pitch)) = (foot_path(&left, gait, lp), foot_path(&right, gait, rp));
        // The hips: turned towards the leading leg, tilted down on the swing
        // side, swaying over the standing foot and leaning into the motion.
        let yaw = -gait.yaw * cos(turn);
        let side = sin(turn - 0.3);
        let hips_bend =
            Quat::from_rotation_y(yaw) * Quat::from_rotation_z(gait.roll * side) * Quat::from_rotation_x(gait.lean);
        // Highest in the middle of each stance (or flight, when running).
        let top = if gait.duty < 0.5 {
            0.5 * gait.duty + 0.25
        } else {
            0.5 * gait.duty
        };
        let mut hips = Vec3::new(
            gait.sway * side,
            -0.02 * left.length + gait.bounce * cos(2.0 * (turn - TAU * top)),
            0.0,
        );
        // Never ask a leg to be longer than it is: sink until both can reach.
        for (leg, at) in [(&left, l_at), (&right, r_at)] {
            let hip = hips_rest - Vec3::Y * floor + hips + hips_bend * leg.hip_offset;
            let flat = Vec3::new(at.x - hip.x, 0.0, at.z - hip.z).length();
            let reach = leg.length * 0.992;
            let highest = at.y + (reach * reach - flat * flat).max(0.0).sqrt();
            hips.y -= (hip.y - highest).max(0.0);
        }
        // The chest turns against the hips; the head stays on the road.
        let counter = Quat::from_rotation_y(-yaw * 0.6) * Quat::from_rotation_z(-gait.roll * side * 0.45);
        let level = Quat::from_rotation_y(yaw * 0.4) * Quat::from_rotation_x(-gait.lean * 0.5);
        // Arms hang from the T-pose and swing against the legs.
        let swing = gait.arm_swing * cos(turn);
        let arm = |x: f32, swing: f32| {
            let forward = (-swing / gait.arm_swing.max(1e-3)).max(0.0);
            (
                Quat::from_rotation_x(swing) * Quat::from_rotation_z(-1.36 * x),
                Quat::from_rotation_y(-x * (gait.elbow + 0.25 * forward)),
            )
        };
        let ((l_upper, l_fore), (r_upper, r_fore)) = (arm(1.0, swing), arm(-1.0, -swing));
        let mut pose = figure.pose(
            &[
                ("hips", hips_bend),
                ("spine", counter),
                ("spine1", counter),
                ("spine2", counter),
                ("neck", level),
                ("head", level),
                ("l_upper_arm", l_upper),
                ("l_forearm", l_fore),
                ("r_upper_arm", r_upper),
                ("r_forearm", r_fore),
            ],
            hips,
        );
        let lift = Vec3::Y * floor;
        figure.place_foot(&mut pose, &left, l_at + lift, l_pitch);
        figure.place_foot(&mut pose, &right, r_at + lift, r_pitch);
        // Root motion: the whole figure travels at the speed of the gait.
        let hips_joint = figure.roles["hips"];
        let parent = figure.skeleton.joints[hips_joint]
            .parent
            .map_or(Quat::IDENTITY, |p| figure.rest_rotations[p as usize]);
        pose.local[hips_joint].translation += parent.inverse() * Vec3::new(0.0, 0.0, gait.speed * time);
        pose
    };
    bake(
        figure.skeleton,
        name,
        duration,
        true,
        BAKE_FPS.max(40.0 / duration),
        pose_at,
    )
}

/// Settings for [`idle_clip`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdleSettings {
    /// Length of the loop in seconds.
    pub duration: f32,
    /// Scales the shifting of weight and the looking around.
    pub amount: f32,
    /// Changes the timing of the small movements, so a crowd does not sway in step.
    pub seed: u32,
}

impl Default for IdleSettings {
    fn default() -> Self {
        Self {
            duration: 8.0,
            amount: 1.0,
            seed: 0,
        }
    }
}

/// A looping stand: arms down, weight shifting from foot to foot, a breath
/// every few seconds and the head drifting around. The feet stay planted.
pub fn idle_clip(skeleton: &Skeleton, settings: &IdleSettings) -> Clip {
    let figure = Figure::new(skeleton).expect("a skeleton with hips and legs");
    let scale = figure.stature() / 1.75;
    let duration = settings.duration.max(1.0);
    let (left, right) = (figure.leg("l"), figure.leg("r"));
    let floor = figure.floor();
    let a = settings.amount;
    let offset = |k: u32| wurld_core::hash::rand01(settings.seed, k) * TAU;
    // Every wave fits the loop a whole number of times, so the ends meet.
    let wave = |time: f32, cycles: f32, k: u32| sin(TAU * cycles * time / duration + offset(k));
    let breaths = (duration / 4.0).round().max(1.0);
    let pose_at = |time: f32| {
        let shift = wave(time, 1.0, 0) * 0.7 + wave(time, 2.0, 1) * 0.3;
        let breath = wave(time, breaths, 2);
        let hips = Vec3::new(
            0.018 * scale * a * shift,
            -0.012 * left.length,
            0.006 * scale * a * wave(time, 2.0, 3),
        );
        let hips_bend = Quat::from_rotation_z(0.025 * a * shift) * Quat::from_rotation_y(0.03 * a * wave(time, 1.0, 4));
        let spine = Quat::from_rotation_z(-0.012 * a * shift) * Quat::from_rotation_x(-0.008 * breath);
        let look = Quat::from_rotation_y(0.1 * a * wave(time, 1.0, 5) + 0.04 * a * wave(time, 3.0, 6))
            * Quat::from_rotation_x(0.03 * a * wave(time, 2.0, 7));
        let arm = |x: f32, k: u32| {
            Quat::from_rotation_x(0.03 * a * wave(time, 2.0, k)) * Quat::from_rotation_z(-x * (1.36 - 0.012 * breath))
        };
        let mut pose = figure.pose(
            &[
                ("hips", hips_bend),
                ("spine", spine),
                ("spine1", spine),
                ("spine2", spine),
                ("neck", look),
                ("head", look),
                ("l_clavicle", Quat::from_rotation_z(0.02 * breath)),
                ("r_clavicle", Quat::from_rotation_z(-0.02 * breath)),
                ("l_upper_arm", arm(1.0, 8)),
                ("r_upper_arm", arm(-1.0, 9)),
                ("l_forearm", Quat::from_rotation_y(-0.22)),
                ("r_forearm", Quat::from_rotation_y(0.22)),
            ],
            hips,
        );
        for leg in [&left, &right] {
            let at = Vec3::new(leg.x, floor + leg.ankle, figure.rest_positions[leg.foot].z);
            figure.place_foot(&mut pose, leg, at, 0.0);
        }
        pose
    };
    bake(skeleton, "idle", duration, true, BAKE_FPS, pose_at)
}

/// A looping breath as a small difference from the rest pose, made to be
/// layered additively over other motion. `rate` is breaths per minute and
/// `depth` scales the movement.
pub fn breathe_clip(skeleton: &Skeleton, rate: f32, depth: f32) -> Clip {
    let roles = crate::retarget::roles(skeleton);
    let (_, rest) = world_transforms(skeleton, &rest_pose(skeleton));
    let duration = 60.0 / rate.clamp(2.0, 120.0);
    bake(skeleton, "breathe", duration, true, BAKE_FPS, |time| {
        // In quicker than out.
        let phase = (time / duration).rem_euclid(1.0);
        let breath = if phase < 0.4 {
            smoothstep(0.0, 0.4, phase)
        } else {
            1.0 - smoothstep(0.4, 1.0, phase)
        } * depth;
        let mut pose = rest_pose(skeleton);
        let (_, mut rotations) = world_transforms(skeleton, &pose);
        let mut turn = |role: &str, bend: Quat| {
            if let Some(&joint) = roles.get(role) {
                let world = (bend * rest[joint]).normalize();
                set_world_rotation(skeleton, &mut pose, &mut rotations, joint, world);
            }
        };
        // The chest lifts and tips back; the shoulders rise; the head stays level.
        turn("spine1", Quat::from_rotation_x(-0.012 * breath));
        turn("spine2", Quat::from_rotation_x(-0.03 * breath));
        turn("neck", Quat::IDENTITY);
        turn(
            "l_clavicle",
            Quat::from_rotation_x(-0.03 * breath) * Quat::from_rotation_z(0.035 * breath),
        );
        turn(
            "r_clavicle",
            Quat::from_rotation_x(-0.03 * breath) * Quat::from_rotation_z(-0.035 * breath),
        );
        pose
    })
}

/// A jointed mannequin for a skeleton, in its rest pose and bound to it: a
/// rounded segment for each bone, a head, hands and feet. Each segment
/// follows one joint, like an artist's wooden figure, so it deforms cleanly
/// with any motion. Point colours come from `skin`, `top`, `bottom` and
/// `shoes`. Detail is the number of sides of each segment.
pub fn mannequin(skeleton: &Skeleton, detail: usize, colors: [Vec3; 4]) -> Geometry {
    let [skin, top, bottom, shoes] = colors;
    let roles = crate::retarget::roles(skeleton);
    let (p, _) = world_transforms(skeleton, &rest_pose(skeleton));
    let floor = p.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let stature = roles.get("head").map_or(1.75, |&h| (p[h].y - floor) / 0.9);
    let s = stature;
    let mut builder = Segments {
        geo: Geometry::new(),
        colors: Vec::new(),
        bones: Vec::new(),
        sides: detail.clamp(4, 24),
    };
    let at = |role: &str| roles.get(role).map(|&j| (j, p[j]));
    // Trunk: wide and shallow, in three parts that overlap.
    if let (Some((hips, a)), Some((_, b))) = (at("hips"), at("spine")) {
        builder.add(
            hips,
            a - Vec3::Y * 0.05 * s,
            b + Vec3::Y * 0.02 * s,
            [0.095 * s, 0.07 * s],
            [0.085 * s, 0.062 * s],
            bottom,
        );
    }
    for (role, next, width) in [
        ("spine", "spine1", 0.082),
        ("spine1", "spine2", 0.088),
        ("spine2", "neck", 0.098),
    ] {
        if let (Some((joint, a)), Some((_, b))) = (at(role), at(next)) {
            let taper = if next == "neck" { 0.8 } else { 1.04 };
            builder.add(joint, a, b, [width * s, 0.062 * s], [width * taper * s, 0.058 * s], top);
        }
    }
    if let (Some((neck, a)), Some((head, b))) = (at("neck"), at("head")) {
        builder.add(neck, a, b, [0.03 * s, 0.03 * s], [0.028 * s, 0.028 * s], skin);
        builder.add(
            head,
            b + Vec3::new(0.0, 0.015 * s, 0.01 * s),
            b + Vec3::new(0.0, 0.085 * s, 0.012 * s),
            [0.04 * s, 0.048 * s],
            [0.042 * s, 0.05 * s],
            skin,
        );
    }
    for side in ["l", "r"] {
        let role = |part: &str| format!("{side}_{part}");
        let get = |part: &str| at(&role(part));
        if let (Some((thigh, a)), Some((calf, b)), Some((foot, c))) = (get("thigh"), get("calf"), get("foot")) {
            builder.add(thigh, a, b, [0.05 * s, 0.05 * s], [0.036 * s, 0.036 * s], bottom);
            builder.add(calf, b, c, [0.034 * s, 0.034 * s], [0.022 * s, 0.022 * s], bottom);
            let sole = Vec3::new(c.x, floor + 0.018 * s, c.z);
            match get("toe") {
                Some((toe, d)) => {
                    let ball = Vec3::new(d.x, floor + 0.014 * s, d.z);
                    builder.add(
                        foot,
                        sole - Vec3::Z * 0.03 * s,
                        ball,
                        [0.027 * s, 0.02 * s],
                        [0.03 * s, 0.014 * s],
                        shoes,
                    );
                    builder.add(
                        toe,
                        ball,
                        ball + Vec3::Z * 0.035 * s,
                        [0.03 * s, 0.014 * s],
                        [0.024 * s, 0.01 * s],
                        shoes,
                    );
                }
                None => builder.add(
                    foot,
                    sole - Vec3::Z * 0.03 * s,
                    sole + Vec3::Z * 0.1 * s,
                    [0.027 * s, 0.02 * s],
                    [0.026 * s, 0.012 * s],
                    shoes,
                ),
            }
        }
        if let (Some((upper, a)), Some((fore, b)), Some((hand, c))) = (get("upper_arm"), get("forearm"), get("hand")) {
            if let Some((clavicle, k)) = get("clavicle") {
                builder.add(clavicle, k, a, [0.03 * s, 0.03 * s], [0.034 * s, 0.034 * s], top);
            }
            builder.add(upper, a, b, [0.03 * s, 0.03 * s], [0.024 * s, 0.024 * s], top);
            builder.add(fore, b, c, [0.023 * s, 0.023 * s], [0.017 * s, 0.017 * s], skin);
            let reach = (c - b).normalize_or(Vec3::X);
            builder.add(
                hand,
                c,
                c + reach * 0.085 * s,
                [0.012 * s, 0.024 * s],
                [0.008 * s, 0.02 * s],
                skin,
            );
        }
    }
    let Segments {
        mut geo, colors, bones, ..
    } = builder;
    let n = geo.num_points();
    let points = geo.points_mut();
    points.set(names::CD, colors).expect("one colour per point");
    points
        .set(
            BONE_INDEX,
            bones.iter().map(|&b| Vec4::new(b as f32, 0.0, 0.0, 0.0)).collect(),
        )
        .expect("one bone per point");
    points
        .set(BONE_WEIGHT, vec![Vec4::new(1.0, 0.0, 0.0, 0.0); n])
        .expect("one weight per point");
    geo.compute_normals();
    geo
}

struct Segments {
    geo: Geometry,
    colors: Vec<Vec3>,
    bones: Vec<usize>,
    sides: usize,
}

impl Segments {
    /// A rounded segment from `a` to `b` bound to `joint`. The radii are
    /// (sideways, front to back) for upright bones, and (vertical, front to
    /// back) for bones that lie along X.
    fn add(&mut self, joint: usize, a: Vec3, b: Vec3, radius_a: [f32; 2], radius_b: [f32; 2], color: Vec3) {
        let axis = (b - a).normalize_or(Vec3::Y);
        // Cross-section axes: `v` is as close to forward (+Z) as it can be.
        let side = if axis.z.abs() > 0.9 { Vec3::Y } else { Vec3::Z };
        let u = side.cross(axis).normalize();
        let v = axis.cross(u);
        // Rings from one rounded end to the other: (place along the bone, size).
        let rings = [
            (-0.55, 0.0),
            (-0.35, 0.7),
            (0.0, 1.0),
            (1.0, 1.0),
            (1.35, 0.7),
            (1.55, 0.0),
        ];
        let length = a.distance(b);
        let first = self.geo.num_points() as u32;
        let n = self.sides as u32;
        for (k, &(along, size)) in rings.iter().enumerate() {
            let t: f32 = if k < 3 { 0.0 } else { 1.0 };
            let radius = [
                radius_a[0] + (radius_b[0] - radius_a[0]) * t,
                radius_a[1] + (radius_b[1] - radius_a[1]) * t,
            ];
            // The caps bulge by about one radius.
            let cap = radius[0].min(radius[1]);
            let centre = if along < 0.0 {
                a + axis * along * cap
            } else if along > 1.0 {
                b + axis * (along - 1.0) * cap
            } else {
                a + axis * along * length
            };
            if size == 0.0 {
                self.geo.add_point(centre);
            } else {
                for i in 0..n {
                    let angle = TAU * i as f32 / n as f32;
                    self.geo
                        .add_point(centre + (u * cos(angle) * radius[0] + v * sin(angle) * radius[1]) * size);
                }
            }
        }
        // Points: tip, four rings of n, tip.
        let ring = |r: u32, i: u32| first + 1 + r * n + (i % n);
        let last = first + 1 + 4 * n;
        for i in 0..n {
            self.geo.add_polygon(&[first, ring(0, i + 1), ring(0, i)]);
            for r in 0..3 {
                self.geo
                    .add_polygon(&[ring(r, i), ring(r, i + 1), ring(r + 1, i + 1), ring(r + 1, i)]);
            }
            self.geo.add_polygon(&[last, ring(3, i), ring(3, i + 1)]);
        }
        let added = self.geo.num_points() - first as usize;
        self.colors.extend(std::iter::repeat_n(color, added));
        self.bones.extend(std::iter::repeat_n(joint, added));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::{natural_speed, sample_with_root_motion};
    use crate::pose::sample_clip;

    fn foot_positions(skeleton: &Skeleton, clip: &Clip, time: f32) -> [Vec3; 4] {
        let (p, _) = world_transforms(skeleton, &sample_with_root_motion(clip, skeleton, time));
        ["l_foot", "r_foot", "l_toe", "r_toe"].map(|name| p[skeleton.joint_index(name).unwrap()])
    }

    #[test]
    fn humanoid_stands_in_a_t_pose() {
        let skeleton = humanoid(1.8);
        assert_eq!(skeleton.joints.len(), 22);
        let (p, _) = world_transforms(&skeleton, &rest_pose(&skeleton));
        let at = |name: &str| p[skeleton.joint_index(name).unwrap()];
        assert!((at("head").y - 1.62).abs() < 0.01);
        assert!(at("l_hand").x > 0.7 && at("r_hand").x < -0.7, "left is +X");
        assert!(
            at("l_toe").z > 0.1 && at("l_toe").y > 0.0 && at("l_toe").y < 0.03,
            "toes point forward on the floor"
        );
        let figure = Figure::new(&skeleton).unwrap();
        assert!((figure.stature() - 1.8).abs() < 0.01);
        assert_eq!(figure.floor(), 0.0);
        assert_eq!(crate::retarget::roles(&skeleton).len(), 22);
        assert!(Figure::new(&crate::pose::tests::arm()).is_err());
    }

    #[test]
    fn bends_are_in_the_figures_directions() {
        let skeleton = humanoid(1.8);
        let figure = Figure::new(&skeleton).unwrap();
        // Arms down from the T-pose, then the left elbow bent forwards.
        let pose = figure.pose(
            &[
                ("l_upper_arm", Quat::from_rotation_z(-PI / 2.0)),
                ("l_forearm", Quat::from_rotation_y(-PI / 2.0)),
            ],
            Vec3::new(0.0, -0.1, 0.0),
        );
        let (p, _) = world_transforms(&skeleton, &pose);
        let at = |name: &str| p[skeleton.joint_index(name).unwrap()];
        let (shoulder, elbow, wrist) = (at("l_upper_arm"), at("l_forearm"), at("l_hand"));
        assert!((elbow - shoulder).normalize().y < -0.99, "the upper arm hangs");
        assert!((wrist - elbow).normalize().z > 0.99, "the forearm points forward");
        assert!((at("hips").y - (0.53 * 1.8 - 0.1)).abs() < 1e-5);
    }

    #[test]
    fn walk_loops_travels_and_plants_its_feet() {
        let skeleton = humanoid(1.8);
        let settings = WalkSettings::default();
        let walk = walk_clip(&skeleton, &settings);
        assert!(
            walk.looped && walk.duration > 0.8 && walk.duration < 1.3,
            "{}",
            walk.duration
        );
        assert!((natural_speed(&walk, &skeleton) - settings.speed).abs() < 0.01);
        // The loop closes: the last key is the first, moved one stride on.
        let (first, last) = (
            sample_clip(&walk, &skeleton, 0.0),
            sample_clip(&walk, &skeleton, walk.duration - 1e-5),
        );
        for (a, b) in first.local.iter().zip(&last.local).skip(1) {
            assert!(a.rotation.angle_between(b.rotation) < 0.01);
        }
        // Feet never sink through the floor, and never float far above it.
        let mut lowest = f32::INFINITY;
        let mut highest: f32 = 0.0;
        let steps = 120;
        let mut slide: f32 = 0.0;
        let mut previous = foot_positions(&skeleton, &walk, 0.0);
        for k in 1..=steps {
            let time = walk.duration * 2.0 * k as f32 / steps as f32;
            let feet = foot_positions(&skeleton, &walk, time);
            for (now, before) in feet.iter().zip(&previous).take(2) {
                lowest = lowest.min(now.y);
                highest = highest.max(now.y);
                // An ankle near the floor belongs to a planted foot: it must not slide.
                if now.y < 0.08 && before.y < 0.08 {
                    slide = slide.max((now.z - before.z).abs());
                }
            }
            lowest = lowest.min(feet[2].y).min(feet[3].y);
            previous = feet;
        }
        let per_frame = settings.speed * walk.duration * 2.0 / steps as f32;
        assert!(lowest > -0.01, "feet go {lowest} below the floor");
        assert!(
            highest > 0.12 && highest < 0.4,
            "the swing lifts the ankle to {highest}"
        );
        assert!(
            slide < per_frame * 0.5,
            "planted feet slide {slide} of {per_frame} per sample"
        );
        // Left and right are half a cycle apart.
        let a = foot_positions(&skeleton, &walk, 0.2)[0];
        let b = foot_positions(&skeleton, &walk, 0.2 + walk.duration / 2.0)[1];
        assert!((a.y - b.y).abs() < 0.01 && (a.z + settings.speed * walk.duration / 2.0 - b.z).abs() < 0.02);
        // A slower, shorter walk.
        let slow = walk_clip(&skeleton, &WalkSettings { speed: 0.7, ..settings });
        assert!((natural_speed(&slow, &skeleton) - 0.7).abs() < 0.01 && slow.duration > walk.duration);
    }

    #[test]
    fn run_has_a_flight_phase() {
        let skeleton = humanoid(1.8);
        let run = run_clip(&skeleton, &RunSettings::default());
        assert!(run.duration < 0.9 && (natural_speed(&run, &skeleton) - 3.6).abs() < 0.02);
        let mut airborne = 0;
        for k in 0..60 {
            let feet = foot_positions(&skeleton, &run, run.duration * k as f32 / 60.0);
            assert!(feet.iter().all(|f| f.y > -0.01), "{feet:?}");
            if feet[0].y > 0.1 && feet[1].y > 0.1 {
                airborne += 1;
            }
        }
        assert!(airborne > 6, "both feet are off the ground in {airborne} of 60 samples");
    }

    #[test]
    fn idle_and_breath_loop_quietly() {
        let skeleton = humanoid(1.8);
        let idle = idle_clip(&skeleton, &IdleSettings::default());
        assert_eq!((idle.duration, idle.looped), (8.0, true));
        assert_eq!(natural_speed(&idle, &skeleton), 0.0);
        let rest_feet = foot_positions(&skeleton, &idle, 0.0);
        let mut moved: f32 = 0.0;
        for k in 0..40 {
            let time = k as f32 * 0.2;
            let feet = foot_positions(&skeleton, &idle, time);
            assert!((feet[0] - rest_feet[0]).length() < 0.004, "feet stay planted");
            let (p, _) = world_transforms(&skeleton, &sample_clip(&idle, &skeleton, time));
            moved = moved.max((p[5] - world_transforms(&skeleton, &sample_clip(&idle, &skeleton, 0.0)).0[5]).length());
            let hand = p[skeleton.joint_index("l_hand").unwrap()];
            assert!(hand.y < 1.0 && hand.x < 0.45, "arms hang: {hand}");
        }
        assert!(moved > 0.01 && moved < 0.12, "the head drifts {moved}");
        assert_ne!(
            idle,
            idle_clip(
                &skeleton,
                &IdleSettings {
                    seed: 1,
                    ..Default::default()
                }
            )
        );
        let breath = breathe_clip(&skeleton, 15.0, 1.0);
        assert_eq!(breath.duration, 4.0);
        let chest = skeleton.joint_index("spine2").unwrap();
        let (a, b) = (
            sample_clip(&breath, &skeleton, 0.0),
            sample_clip(&breath, &skeleton, 1.6),
        );
        assert_eq!(a.local[chest].rotation, Quat::IDENTITY);
        assert!(b.local[chest].rotation.angle_between(Quat::IDENTITY) > 0.01);
    }

    #[test]
    fn mannequin_is_closed_bound_and_faces_out() {
        let skeleton = humanoid(1.8);
        let colors = [Vec3::splat(0.8), Vec3::X, Vec3::Z, Vec3::ZERO];
        let geo = mannequin(&skeleton, 8, colors);
        geo.validate().unwrap();
        let bounds = geo.bounds();
        assert!(bounds.min.y > -0.01 && bounds.min.y < 0.02, "{bounds:?}");
        assert!((bounds.max.y - 1.8).abs() < 0.06, "{bounds:?}");
        assert!(bounds.max.x > 0.8 && bounds.min.x < -0.8);
        // Every segment is closed and winds anticlockwise seen from outside.
        let (points_per, prims_per) = (4 * 8 + 2, 5 * 8);
        assert_eq!(geo.num_points() % points_per, 0);
        let segments = geo.num_points() / points_per;
        assert_eq!(geo.num_prims(), segments * prims_per);
        for segment in 0..segments {
            let middle = geo.positions()[segment * points_per..(segment + 1) * points_per]
                .iter()
                .sum::<Vec3>()
                / points_per as f32;
            for prim in segment * prims_per..(segment + 1) * prims_per {
                let points = geo.prim_points(prim);
                let centre = points.iter().map(|&i| geo.positions()[i as usize]).sum::<Vec3>() / points.len() as f32;
                assert!(
                    geo.prim_area_normal(prim).dot(centre - middle) > 0.0,
                    "segment {segment}, prim {prim}"
                );
            }
        }
        let bones = geo.points().get::<Vec4>(BONE_INDEX).unwrap();
        assert!(bones.iter().all(|b| (b.x as usize) < skeleton.joints.len()));
        assert!(geo.num_prims() < 1500, "{} prims", geo.num_prims());
    }
}
