//! Posing a face. An [`Expression`] holds the 52 channels that ARKit and most
//! capture tools use, by the same names, so a performance can be keyed by hand,
//! generated, or read from a capture.
//!
//! The channels move the rest sculpt with smooth fields rather than stored
//! shapes. They work on any [`Head`], and hair, lashes and brows follow by
//! going through the same function as the skin.

use crate::eye::cornea_bulge;
use crate::head::{EyePoint, Head, libm_asin};
use wurld_core::math::{exp, smoothstep};
use wurld_core::{Quat, Vec3};

/// The channel names, in the order an [`Expression`] stores them.
pub const CHANNELS: [&str; 52] = [
    "browDownLeft",
    "browDownRight",
    "browInnerUp",
    "browOuterUpLeft",
    "browOuterUpRight",
    "cheekPuff",
    "cheekSquintLeft",
    "cheekSquintRight",
    "eyeBlinkLeft",
    "eyeBlinkRight",
    "eyeLookDownLeft",
    "eyeLookDownRight",
    "eyeLookInLeft",
    "eyeLookInRight",
    "eyeLookOutLeft",
    "eyeLookOutRight",
    "eyeLookUpLeft",
    "eyeLookUpRight",
    "eyeSquintLeft",
    "eyeSquintRight",
    "eyeWideLeft",
    "eyeWideRight",
    "jawForward",
    "jawLeft",
    "jawOpen",
    "jawRight",
    "mouthClose",
    "mouthDimpleLeft",
    "mouthDimpleRight",
    "mouthFrownLeft",
    "mouthFrownRight",
    "mouthFunnel",
    "mouthLeft",
    "mouthLowerDownLeft",
    "mouthLowerDownRight",
    "mouthPressLeft",
    "mouthPressRight",
    "mouthPucker",
    "mouthRight",
    "mouthRollLower",
    "mouthRollUpper",
    "mouthShrugLower",
    "mouthShrugUpper",
    "mouthSmileLeft",
    "mouthSmileRight",
    "mouthStretchLeft",
    "mouthStretchRight",
    "mouthUpperUpLeft",
    "mouthUpperUpRight",
    "noseSneerLeft",
    "noseSneerRight",
    "tongueOut",
];

/// How far each channel is pushed, 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Expression {
    values: [f32; CHANNELS.len()],
}

impl Default for Expression {
    fn default() -> Self {
        Self {
            values: [0.0; CHANNELS.len()],
        }
    }
}

/// Blends a value of the two sides of the face.
type Mix<'a> = dyn Fn(&dyn Fn(&Side) -> f32) -> f32 + 'a;

impl Expression {
    /// The slots a name refers to. A name without its `Left` or `Right`
    /// refers to both sides, so `mouthSmile` is a whole smile.
    fn slots(name: &str) -> impl Iterator<Item = usize> {
        CHANNELS.iter().enumerate().filter_map(move |(i, c)| {
            let whole = c.strip_suffix("Left").or(c.strip_suffix("Right"));
            (*c == name || (whole == Some(name) && !matches!(name, "jaw" | "mouth"))).then_some(i)
        })
    }

    pub fn is_channel(name: &str) -> bool {
        Self::slots(name).next().is_some()
    }

    /// Sets a channel, or both sides of one. Unknown names do nothing; check
    /// them with [`Expression::is_channel`] where they enter.
    pub fn set(&mut self, name: &str, value: f32) {
        for i in Self::slots(name) {
            self.values[i] = value;
        }
    }

    pub fn add(&mut self, name: &str, value: f32) {
        for i in Self::slots(name) {
            self.values[i] += value;
        }
    }

    pub fn get(&self, name: &str) -> f32 {
        Self::slots(name).next().map_or(0.0, |i| self.values[i])
    }

    pub fn with(mut self, name: &str, value: f32) -> Self {
        self.set(name, value);
        self
    }

    /// Yaw towards the character's left and pitch up of an eye, in radians.
    pub fn gaze(&self, side: f32) -> (f32, f32) {
        let s = if side > 0.0 { "Left" } else { "Right" };
        let v = |n: &str| self.get(&format!("eyeLook{n}{s}"));
        ((v("Out") - v("In")) * side * 0.60, (v("Up") - v("Down")) * 0.45)
    }

    /// Points one eye, in radians.
    pub fn look_one(&mut self, name: &str, side: f32, yaw: f32, pitch: f32) {
        let out = (yaw * side / 0.60).clamp(-1.0, 1.0);
        let up = (pitch / 0.45).clamp(-1.0, 1.0);
        for (way, v) in [("Out", out), ("In", -out), ("Up", up), ("Down", -up)] {
            self.set(&format!("eyeLook{way}{name}"), v.max(0.0));
        }
    }
}

/// One side's worth of the channels that come in pairs.
#[derive(Clone, Copy, Debug, Default)]
struct Side {
    brow_down: f32,
    brow_outer: f32,
    cheek: f32,
    blink: f32,
    squint: f32,
    wide: f32,
    look_up: f32,
    /// Which way the eye looks, with the outer side as +X on both sides.
    gaze: Vec3,
    dimple: f32,
    frown: f32,
    lower_down: f32,
    press: f32,
    smile: f32,
    stretch: f32,
    upper_up: f32,
    sneer: f32,
}

/// An expression ready to move many points of one head.
pub struct FaceRig<'a> {
    head: &'a Head,
    sides: [Side; 2],
    brow_inner: f32,
    puff: f32,
    jaw: Quat,
    jaw_shift: Vec3,
    tongue: f32,
    close: f32,
    funnel: f32,
    pucker: f32,
    shift: f32,
    roll: [f32; 2],
    shrug: [f32; 2],
}

fn bell(x: f32) -> f32 {
    exp(-x * x)
}

fn blob(p: Vec3, centre: Vec3, radii: Vec3) -> f32 {
    exp(-((p - centre) / radii).length_squared())
}

impl<'a> FaceRig<'a> {
    pub fn new(head: &'a Head, e: &Expression) -> Self {
        let side = |s: &str, sign: f32| {
            let v = |n: &str| e.get(&format!("{n}{s}"));
            Side {
                brow_down: v("browDown"),
                brow_outer: v("browOuterUp"),
                cheek: v("cheekSquint"),
                blink: v("eyeBlink"),
                squint: v("eyeSquint"),
                wide: v("eyeWide"),
                look_up: e.gaze(sign).1,
                gaze: {
                    let (yaw, pitch) = e.gaze(sign);
                    let d = Quat::from_rotation_y(yaw) * (Quat::from_rotation_x(-pitch) * Vec3::Z);
                    Vec3::new(d.x * sign, d.y, d.z)
                },
                dimple: v("mouthDimple"),
                frown: v("mouthFrown"),
                lower_down: v("mouthLowerDown"),
                press: v("mouthPress"),
                smile: v("mouthSmile"),
                stretch: v("mouthStretch"),
                upper_up: v("mouthUpperUp"),
                sneer: v("noseSneer"),
            }
        };
        Self {
            head,
            sides: [side("Left", 1.0), side("Right", -1.0)],
            brow_inner: e.get("browInnerUp"),
            puff: e.get("cheekPuff"),
            jaw: Quat::from_rotation_x(e.get("jawOpen") * 0.42),
            jaw_shift: Vec3::new(
                (e.get("jawLeft") - e.get("jawRight")) * 0.7,
                0.0,
                e.get("jawForward") * 0.7,
            ),
            tongue: e.get("tongueOut"),
            close: e.get("mouthClose"),
            funnel: e.get("mouthFunnel"),
            pucker: e.get("mouthPucker"),
            shift: e.get("mouthLeft") - e.get("mouthRight"),
            roll: [e.get("mouthRollUpper"), e.get("mouthRollLower")],
            shrug: [e.get("mouthShrugUpper"), e.get("mouthShrugLower")],
        }
    }

    fn hinge(&self) -> Vec3 {
        Vec3::new(0.0, -2.2, -1.2)
    }

    /// Moves something fixed to the lower jaw: the lower teeth and the tongue.
    pub fn jaw_point(&self, p: Vec3) -> Vec3 {
        self.hinge() + self.jaw * (p - self.hinge()) + self.jaw_shift
    }

    /// Moves the tongue: with the jaw, and up and out to the teeth.
    pub fn tongue_point(&self, p: Vec3) -> Vec3 {
        let front = smoothstep(-6.0, -1.5, p.z - self.head.mouth_z);
        self.jaw_point(p) + Vec3::new(0.0, 0.62, 1.55) * (self.tongue * front)
    }

    /// How much a point of the rest sculpt follows the jaw.
    fn jaw_weight(&self, p: Vec3) -> f32 {
        let s = &self.head.shape;
        let beyond = (p.x.abs() - s.mouth_width * 0.96).max(0.0);
        let back = (self.head.mouth_depth(0.0) - 5.0 - p.z).max(0.0);
        let soft = 0.02 + beyond * 0.95 + back * 0.5;
        let below = smoothstep(soft, -soft * 1.15, p.y - self.head.mouth_y(p.x) - beyond * 0.35);
        // The jaw ends at the neck and in front of the ears.
        let neck = smoothstep(
            -s.chin_drop - 5.5,
            -s.chin_drop - 1.0,
            p.y + (p.z - 4.0).min(0.0) * 0.35,
        );
        // Between the corners the lips part in an arc, so the corners stay joined.
        let t = (p.x / (s.mouth_width * 0.96)).clamp(-1.0, 1.0);
        let arc = 0.5 * (1.0 - (1.0 - t * t).sqrt());
        let near = bell((p.y - self.head.mouth_y(p.x)) / 1.9) * bell((p.z - self.head.mouth_depth(p.x)).min(0.0) / 5.0);
        let held = below + near * arc * (1.0 - 2.0 * below);
        held * neck * smoothstep(-3.5, 2.5, p.z)
    }

    /// Where a point of the rest sculpt goes.
    pub fn point(&self, rest: Vec3) -> Vec3 {
        let h = self.head;
        let s = &h.shape;
        if rest.z < -4.0 {
            return rest;
        }
        let left = smoothstep(-0.7, 0.7, rest.x);
        let mix = |f: &dyn Fn(&Side) -> f32| f(&self.sides[0]) * left + f(&self.sides[1]) * (1.0 - left);
        let side = if rest.x >= 0.0 { 1.0 } else { -1.0 };
        let m = Vec3::new(rest.x.abs(), rest.y, rest.z);
        let out = Vec3::new(side, 1.0, 1.0);
        let mut p = rest;

        // Brows and forehead.
        let brow_y = h.eye.y + s.eye_radius * 1.45;
        let up = |x: f32, w: f32| blob(m, Vec3::new(x, brow_y + 0.4, h.eye.z + 2.4), Vec3::new(w, 2.0, 5.0));
        let inner = up(0.0, 3.1);
        let middle = up(3.6, 3.0);
        let outer = up(5.8, 2.6);
        p.y += self.brow_inner * inner * 1.25 + mix(&|c| c.brow_outer) * outer * 1.1;
        let down = mix(&|c| c.brow_down);
        p += out * Vec3::new(-0.12 * m.x * inner, -0.95 * inner - 0.55 * middle, 0.15 * inner) * down;

        // Cheeks.
        let smile = mix(&|c| c.smile);
        let cheek = blob(m, Vec3::new(s.cheek_out + 0.6, -3.7, 7.4), Vec3::new(2.7, 2.1, 4.0));
        let raise = 0.75 * smile + 0.8 * mix(&|c| c.cheek);
        p += out * Vec3::new(0.30, 0.85, 0.42) * cheek * raise;
        p += out
            * Vec3::new(0.9, 0.0, 0.55)
            * blob(m, Vec3::new(4.6, -s.mouth_drop + 0.8, 6.8), Vec3::splat(2.6))
            * self.puff;
        let wing = blob(
            m,
            h.nose + Vec3::new(s.nose_width + 0.2, 0.0, 0.3),
            Vec3::new(1.0, 1.0, 1.6),
        );
        p += out * Vec3::new(0.12, 0.42, 0.0) * wing * (mix(&|c| c.sneer) + 0.25 * smile);

        p = self.lips(rest, p, m, out, &mix);
        p = self.lids(rest, p, side, self.sides[usize::from(rest.x < 0.0)]);

        let w = self.jaw_weight(rest);
        if w > 0.0 {
            p = p.lerp(self.jaw_point(p), w);
        }
        p
    }

    fn lips(&self, rest: Vec3, mut p: Vec3, m: Vec3, out: Vec3, mix: &Mix) -> Vec3 {
        let h = self.head;
        let s = &h.shape;
        let w = s.mouth_width;
        let y = rest.y - h.mouth_y(rest.x);
        let t = rest.x / w;
        let depth = h.mouth_depth(rest.x);
        let near = bell((rest.z - depth).min(0.0) / 2.2);
        let reach = bell(y / 1.5) * near * smoothstep(1.7, 0.8, t.abs());
        if reach < 1e-4 && (m.x > 8.0 || y.abs() > 6.0) {
            return p;
        }
        let upper = y >= 0.0;
        let (sign, lip) = if upper { (1.0, 0) } else { (-1.0, 1) };

        // The sculpt's lips are parted; close them, and then a little more when they press.
        let gap = 0.20 * (1.0 - (t / 0.97) * (t / 0.97)).max(0.0);
        let press = mix(&|c| c.press);
        let open = mix(&|c| if upper { c.upper_up } else { c.lower_down });
        let seal = bell(y / 0.85) * near;
        p.y -= sign * (gap * 0.97 + press * 0.05) * seal;
        // `mouthClose` keeps the lips together while the jaw drops.
        if self.close > 0.0 {
            let drop = (h.mouth_z - self.hinge().z) * libm_sin(self.jaw);
            p.y += self.close * drop * reach * if upper { -0.45 } else { 0.55 };
        }
        p.y += sign * open * 0.62 * reach * (1.0 - t * t).max(0.0);
        p.z += open * 0.10 * reach;

        // Corners: smile, frown, stretch and dimple.
        let rise = if t.abs() < 1.0 {
            t * t * (1.6 - 0.6 * t * t)
        } else {
            bell((m.x - w) / 1.9)
        };
        let corner = rise * bell(y / 1.7) * bell((rest.z - depth).min(0.0) / 2.6);
        let (smile, frown) = (mix(&|c| c.smile), mix(&|c| c.frown));
        let (stretch, dimple) = (mix(&|c| c.stretch), mix(&|c| c.dimple));
        p += out * corner * (Vec3::new(0.95, 1.05, -0.62) * smile + Vec3::new(0.05, -0.80, -0.10) * frown);
        p += out * corner * (Vec3::new(0.80, -0.22, -0.40) * stretch + Vec3::new(0.35, 0.10, -0.55) * dimple);
        // A smile draws the lips thin against the teeth.
        p.z -= 0.16 * smile * reach * (1.0 - t * t).max(0.0);
        p.y += 0.05 * smile * reach * (1.0 - t * t).max(0.0);

        // Pucker and funnel draw the corners in and the lips forward.
        let round = 0.46 * self.pucker + 0.30 * self.funnel;
        p.x -= rest.x * round * reach.max(corner * 0.85);
        p.z += (0.62 * self.pucker + 0.45 * self.funnel) * reach * (1.0 - 0.5 * t * t).max(0.0);
        p.y += sign * (0.42 * self.funnel - 0.03 * self.pucker) * reach * (1.0 - 0.6 * t * t).max(0.0);

        p.x += 0.9 * self.shift * bell(y / 2.4) * near * smoothstep(2.4, 0.6, t.abs());
        let roll = self.roll[lip] * bell(y / 0.8) * near;
        p.y -= sign * roll * 0.16;
        p.z -= roll * 0.30;
        p.y += self.shrug[lip] * reach * 0.38;
        p
    }

    /// How far a lid margin turns about the eyeball, in radians.
    fn lid_shift(&self, azimuth: f32, upper: bool, c: Side) -> f32 {
        let (up, low) = self.head.lid_margins(azimuth);
        let opening = up - low;
        // The lids meet a little above the lower margin.
        let meet = low + opening * 0.20;
        let closed = c.blink.clamp(0.0, 1.0);
        if upper {
            let relax = 0.13 + 0.16 * c.squint - 0.12 * c.wide - 0.38 * c.look_up;
            let resting = up - opening * relax.clamp(-0.06, 0.8);
            resting + (meet - resting) * closed - up
        } else {
            let lift = (0.30 * c.squint + 0.22 * c.cheek + 0.16 * c.smile + 0.12 * c.look_up).clamp(-0.1, 0.7);
            let resting = low + opening * lift;
            resting + (meet - resting) * closed - low
        }
    }

    /// Moves a point of an eyelash, which swings with the lid margin it grows from.
    pub fn lash_point(&self, rest: Vec3, root_azimuth: f32, upper: bool) -> Vec3 {
        let side = if rest.x >= 0.0 { 1.0 } else { -1.0 };
        let e = self.head.around_eye(rest);
        let c = self.sides[usize::from(rest.x < 0.0)];
        let shift = self.lid_shift(root_azimuth, upper, c);
        let p = self.head.from_eye(
            EyePoint {
                elevation: e.elevation + shift,
                ..e
            },
            side,
        );
        self.over_cornea(p, side, c)
    }

    /// Slides the lids over the eyeball.
    fn lids(&self, rest: Vec3, mut p: Vec3, side: f32, c: Side) -> Vec3 {
        let h = self.head;
        let r = h.shape.eye_radius;
        let e = h.around_eye(rest);
        if e.radius > r + 1.6 || e.azimuth.abs() > 1.5 {
            return p;
        }
        let near = smoothstep(r + 1.6, r + 0.35, e.radius) * smoothstep(1.5, 1.1, e.azimuth.abs());
        let (up, low) = h.lid_margins(e.azimuth);
        let upper = e.elevation > (up + low) * 0.5;
        let from = if upper { up } else { low };
        let shift = self.lid_shift(e.azimuth, upper, c);
        // The skin beyond the margin is dragged along less and less.
        let past = (e.elevation - from).abs();
        let inside = if upper { e.elevation < up } else { e.elevation > low };
        let follow = if inside { 1.0 } else { smoothstep(0.75, 0.0, past) };
        let moved = EyePoint {
            // Thicker skin turns less, but always about the eye: a straight path would cut into it.
            elevation: e.elevation + shift * follow * near,
            ..e
        };
        p += h.from_eye(moved, side) - h.from_eye(e, side);
        // Deformation elsewhere must not push the lid into the ball.
        let now = h.around_eye(p);
        let least = r * 1.012 + 0.02;
        if now.radius < least && e.radius >= r {
            p = h.from_eye(
                EyePoint {
                    radius: least.max(e.radius.min(r + 0.25)),
                    ..now
                },
                side,
            );
        }
        self.over_cornea(p, side, c) * near + p * (1.0 - near)
    }

    /// Lifts a point of a lid over the bulge of the cornea, wherever the eye looks.
    fn over_cornea(&self, p: Vec3, side: f32, c: Side) -> Vec3 {
        let out = (Vec3::new(p.x * side, p.y, p.z) - self.head.eye).normalize_or_zero();
        let off = out.cross(c.gaze).length();
        if out.dot(c.gaze) <= 0.0 {
            return p;
        }
        // Slightly wider than any iris, to keep clear of its rim.
        let t = libm_asin(off.min(1.0)) / 0.80;
        let lift = self.head.shape.eye_radius * 1.1 * cornea_bulge(t);
        p + Vec3::new(out.x * side, out.y, out.z) * lift
    }

    /// The rotation of an eyeball on this side.
    pub fn eye_rotation(&self, e: &Expression, side: f32) -> Quat {
        let (yaw, pitch) = e.gaze(side);
        Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-pitch)
    }
}

fn libm_sin(q: Quat) -> f32 {
    // The sine of a rotation about X.
    2.0 * q.x * q.w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::head::FaceShape;

    #[test]
    fn whole_names_set_both_sides_and_channels_are_unique() {
        let e = Expression::default().with("mouthSmile", 0.5);
        assert_eq!((e.get("mouthSmileLeft"), e.get("mouthSmileRight")), (0.5, 0.5));
        assert!(!Expression::is_channel("mouth") && !Expression::is_channel("grin"));
        let mut names = CHANNELS.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), CHANNELS.len());
    }

    #[test]
    fn a_blink_brings_the_lid_margins_together() {
        let head = Head::new(FaceShape::default());
        let r = head.shape.eye_radius + 0.15;
        let gap = |e: &Expression| {
            let rig = FaceRig::new(&head, e);
            let (up, low) = head.lid_margins(0.1);
            let at = |el: f32| {
                rig.point(head.from_eye(
                    EyePoint {
                        azimuth: 0.1,
                        elevation: el,
                        radius: r,
                    },
                    1.0,
                ))
            };
            (at(up + 0.01) - at(low - 0.01)).length()
        };
        let open = gap(&Expression::default());
        let shut = gap(&Expression::default().with("eyeBlink", 1.0));
        assert!(open > 2.0 && shut < 0.15, "open {open}, shut {shut}");
    }

    #[test]
    fn a_closed_lid_covers_the_cornea() {
        let head = Head::new(FaceShape::default());
        let r = head.shape.eye_radius;
        for (yaw, pitch) in [(0.0, 0.0), (0.4, 0.0), (-0.4, -0.3), (0.2, 0.3)] {
            let mut shut = Expression::default().with("eyeBlink", 1.0);
            shut.look_one("Left", 1.0, yaw, pitch);
            let rig = FaceRig::new(&head, &shut);
            let gaze = rig.eye_rotation(&shut, 1.0) * Vec3::Z;
            for i in 0..200 {
                let (azimuth, k) = (-0.4 + 0.08 * (i % 10) as f32, (i / 10) as f32);
                let (up, _) = head.lid_margins(azimuth);
                let lid = EyePoint {
                    azimuth,
                    elevation: up + 0.01 + 0.03 * k,
                    radius: r + 0.1,
                };
                let q = rig.point(head.from_eye(lid, 1.0)) - head.eye;
                let t = libm_asin(q.normalize().cross(gaze).length().min(1.0)) / 43f32.to_radians();
                let clear = q.length() - r * (1.0 + cornea_bulge(t));
                assert!(clear > 0.0, "{clear} cm at {azimuth}, {k} looking {yaw}, {pitch}");
            }
        }
    }

    #[test]
    fn a_blink_keeps_the_layers_of_the_lid_in_order() {
        let head = Head::new(FaceShape::default());
        let r = head.shape.eye_radius;
        let shut = Expression::default().with("eyeBlink", 1.0);
        let rig = FaceRig::new(&head, &shut);
        let (up, _) = head.lid_margins(0.0);
        let under = r * 1.012 + 0.02 + r * cornea_bulge(0.0);
        for i in 0..40 {
            for depth in [0.25, 0.6, 1.0, 1.4] {
                let rest = EyePoint {
                    azimuth: 0.0,
                    elevation: up + 0.02 * i as f32,
                    radius: r + depth,
                };
                let far = (rig.point(head.from_eye(rest, 1.0)) - head.eye).length();
                assert!(far > under, "skin {depth} cm out ends {} cm out", far - r);
            }
        }
    }

    #[test]
    fn the_jaw_moves_the_chin_and_not_the_nose() {
        let head = Head::new(FaceShape::default());
        let (rest, open) = (Expression::default(), Expression::default().with("jawOpen", 1.0));
        let moved = |p: Vec3| (FaceRig::new(&head, &open).point(p) - FaceRig::new(&head, &rest).point(p)).length();
        assert!(moved(head.chin + Vec3::Z * 2.0) > 2.0);
        assert!(moved(head.nose + Vec3::Z) < 0.01);
    }
}
