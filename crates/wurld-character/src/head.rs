//! The head: a face described by a few dozen proportions, sculpted as one
//! distance function.
//!
//! Everything here is in centimetres in head space: the origin is midway
//! between the eyes in height and at the middle of the skull, +Z is the way the
//! face looks and +X is the character's left. The sculpt has its eyes wide
//! open and its lips parted; `face` poses it from there, so one topology
//! serves every expression.

use crate::sdf::{chain, cone, ellipsoid, smax, smin, sphere};
use serde::{Deserialize, Serialize};
use wurld_core::math::{atan2, cos, exp, pow, sin, smoothstep};
use wurld_core::noise::{perlin3, worley3};
use wurld_core::{Quat, Vec3};

/// The proportions of a face, in centimetres unless a line says otherwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FaceShape {
    /// Width, height and depth of the skull, as radii.
    pub skull: Vec3,
    /// Height of the middle of the skull above the eyes.
    pub skull_lift: f32,
    /// Widens the head towards the bottom (above 0) or the top (below 0), as a
    /// share of its width per 10 cm.
    pub taper: f32,
    /// Radii of the lower face.
    pub jaw: Vec3,
    /// How far the lower face sits below the eyes.
    pub jaw_drop: f32,
    pub cheek: f32,
    pub cheek_out: f32,
    pub cheek_drop: f32,
    /// Radii of the muzzle, which carries the mouth, and how far forward it sits.
    pub muzzle: Vec3,
    pub muzzle_out: f32,
    pub chin: f32,
    pub chin_drop: f32,
    pub chin_out: f32,
    pub eye_radius: f32,
    pub eye_spacing: f32,
    pub eye_height: f32,
    /// Height of the upper and lower lid margins when wide open, in degrees.
    pub upper_lid: f32,
    pub lower_lid: f32,
    /// Outer corner lift, in degrees.
    pub eye_tilt: f32,
    pub nose_length: f32,
    pub nose_width: f32,
    pub nose_tip: f32,
    /// How far the nose bridge stands out.
    pub nose_bridge: f32,
    /// How far the tip hangs down.
    pub nose_droop: f32,
    /// How much of a real nose it is: 0 is a plain button, 1 has a bridge, wings and nostrils.
    pub nose_detail: f32,
    pub mouth_width: f32,
    pub mouth_drop: f32,
    pub upper_lip: f32,
    pub lower_lip: f32,
    pub ear: f32,
    /// How far the ears stand out, 0 to 1, and how pointed they are.
    pub ear_flare: f32,
    pub ear_point: f32,
    pub neck: f32,
    /// Strength of brow ridge, folds and slack, 0 for a child to 1 for old age.
    pub age: f32,
}

impl Default for FaceShape {
    /// A child of about nine.
    fn default() -> Self {
        Self {
            skull: Vec3::new(9.8, 9.3, 10.4),
            skull_lift: 4.2,
            taper: 0.0,
            jaw: Vec3::new(7.3, 6.8, 7.4),
            jaw_drop: 4.4,
            cheek: 3.6,
            cheek_out: 4.6,
            cheek_drop: 3.1,
            muzzle: Vec3::new(3.4, 3.0, 3.75),
            muzzle_out: 5.4,
            chin: 2.35,
            chin_drop: 9.6,
            chin_out: 5.6,
            eye_radius: 2.8,
            eye_spacing: 3.7,
            eye_height: 0.0,
            upper_lid: 36.0,
            lower_lid: 29.0,
            eye_tilt: 4.0,
            nose_length: 3.3,
            nose_width: 0.88,
            nose_tip: 1.08,
            nose_bridge: 0.3,
            nose_droop: 0.0,
            nose_detail: 0.0,
            mouth_width: 2.45,
            mouth_drop: 6.6,
            upper_lip: 0.29,
            lower_lip: 0.36,
            ear: 1.0,
            ear_flare: 0.0,
            ear_point: 0.0,
            neck: 3.0,
            age: 0.0,
        }
    }
}

/// Where a point lies around an eye.
#[derive(Clone, Copy, Debug)]
pub struct EyePoint {
    /// Bearing from the way the eye faces, positive towards the ear, in radians.
    pub azimuth: f32,
    pub elevation: f32,
    pub radius: f32,
}

/// A sculpted head, with the places its features ended up.
#[derive(Clone, Debug)]
pub struct Head {
    pub shape: FaceShape,
    /// Centre of the left eye (+X). The right eye mirrors it.
    pub eye: Vec3,
    /// Depth of the face at the middle of the mouth, and how much it falls
    /// away per square centimetre sideways.
    pub mouth_z: f32,
    pub mouth_curve: f32,
    pub nose: Vec3,
    pub chin: Vec3,
    /// Distance from the middle to the ears.
    pub side: f32,
}

const EYE_IN: f32 = 0.80;
const EYE_OUT: f32 = 0.92;

fn bell(x: f32) -> f32 {
    exp(-x * x)
}

impl Head {
    pub fn new(shape: FaceShape) -> Self {
        let mut head = Self {
            eye: Vec3::ZERO,
            mouth_z: 0.0,
            mouth_curve: 0.0,
            nose: Vec3::ZERO,
            chin: Vec3::new(0.0, -shape.chin_drop, shape.chin_out),
            side: 0.0,
            shape,
        };
        let s = head.shape.clone();
        let front = head.surface_z(s.eye_spacing, s.eye_height);
        head.side = head.ear_x();
        head.eye = Vec3::new(s.eye_spacing, s.eye_height, front - s.eye_radius * 0.80);
        head.nose = Vec3::new(
            0.0,
            s.eye_height - s.nose_length,
            head.surface_z(0.0, s.eye_height - s.nose_length),
        );
        let y = head.mouth_y(0.0);
        head.mouth_z = head.surface_z(0.0, y);
        let w = s.mouth_width;
        head.mouth_curve = (head.mouth_z - head.surface_z(w, y)) / (w * w);
        head
    }

    /// Height of the line between the lips.
    pub fn mouth_y(&self, x: f32) -> f32 {
        let t = x / self.shape.mouth_width;
        -self.shape.mouth_drop + 0.10 * t * t
    }

    /// Depth of the face along the line between the lips.
    pub fn mouth_depth(&self, x: f32) -> f32 {
        self.mouth_z - self.mouth_curve * x * x
    }

    /// Distance to the bare head, without features. Hair is kept outside it.
    pub fn scalp(&self, p: Vec3) -> f32 {
        self.mass(p)
    }

    /// The front of the finished face at a height and a distance from the middle.
    pub fn front(&self, x: f32, y: f32) -> Vec3 {
        let mut z = 16.0;
        for _ in 0..90 {
            let step = self.skin(Vec3::new(x, y, z)) * 0.7;
            z -= step;
            if step.abs() < 1e-4 {
                break;
            }
        }
        Vec3::new(x, y, z)
    }

    /// Finds the front of the bare face at a height and a distance from the middle.
    fn surface_z(&self, x: f32, y: f32) -> f32 {
        let mut z = 16.0;
        for _ in 0..80 {
            z -= self.mass(Vec3::new(x, y, z)) * 0.8;
        }
        z
    }

    /// The large masses: skull, jaw, cheeks, chin and neck.
    fn mass(&self, p: Vec3) -> f32 {
        let s = &self.shape;
        let n = s.neck;
        let neck = chain(
            p,
            &[
                (Vec3::new(0.0, -5.0, -2.2), n * 1.05),
                (Vec3::new(0.0, -14.0, -2.8), n),
                (Vec3::new(0.0, -20.0, -3.4), n * 1.25),
            ],
            1.0,
        );
        let wide = (1.0 - s.taper * 0.1 * p.y).clamp(0.55, 1.8);
        let p = Vec3::new(p.x / wide, p.y, p.z);
        let m = Vec3::new((p.x * p.x + 0.02).sqrt(), p.y, p.z);
        let mut d = ellipsoid(p, Vec3::new(0.0, s.skull_lift, -1.3), s.skull);
        d = smin(d, ellipsoid(p, Vec3::new(0.0, -s.jaw_drop, 1.6), s.jaw), 4.0);
        d = smin(d, sphere(m, Vec3::new(s.cheek_out, -s.cheek_drop, 4.75), s.cheek), 3.6);
        // A full brow, so the forehead runs into the nose without a frown.
        d = smin(
            d,
            ellipsoid(
                p,
                Vec3::new(0.0, 2.0, 5.2),
                Vec3::new(5.2, 2.6, 3.5) * (s.skull.x / 9.8).min(1.1),
            ),
            3.0,
        );
        // The muzzle carries the lips clear of the cheeks.
        d = smin(
            d,
            ellipsoid(p, Vec3::new(0.0, -s.mouth_drop + 0.3, s.muzzle_out), s.muzzle),
            3.2,
        );
        d = smin(d, sphere(p, self.chin, s.chin), 3.6);
        if s.age > 0.0 {
            let ridge = chain(
                m,
                &[
                    (Vec3::new(0.0, 2.9, 7.4), 0.9),
                    (Vec3::new(4.0, 3.4, 6.5), 1.0),
                    (Vec3::new(6.6, 2.2, 4.2), 0.7),
                ],
                1.0,
            );
            d = smin(d, ridge + 0.5 * (1.0 - s.age), 1.6);
        }
        smin(d * wide.min(1.0), neck, 2.2)
    }

    /// Bearing, elevation and distance from the eye on this side of the face.
    pub fn around_eye(&self, p: Vec3) -> EyePoint {
        let q = Vec3::new(p.x.abs(), p.y, p.z) - self.eye;
        // The eye sockets face a little outwards.
        let q = Quat::from_rotation_y(-0.13) * q;
        let radius = q.length();
        EyePoint {
            azimuth: atan2(q.x, q.z),
            elevation: libm_asin(q.y / radius.max(1e-6)),
            radius,
        }
    }

    /// Turns a bearing around the eye back into a point on the same side as `side`.
    pub fn from_eye(&self, e: EyePoint, side: f32) -> Vec3 {
        let c = cos(e.elevation);
        let q = Vec3::new(c * sin(e.azimuth), sin(e.elevation), c * cos(e.azimuth)) * e.radius;
        let p = self.eye + Quat::from_rotation_y(0.13) * q;
        Vec3::new(p.x * side, p.y, p.z)
    }

    /// Elevation of the upper and lower lid margins at a bearing, eyes wide open.
    pub fn lid_margins(&self, azimuth: f32) -> (f32, f32) {
        let s = &self.shape;
        let mid = (EYE_OUT - EYE_IN) * 0.5;
        let half = (EYE_OUT + EYE_IN) * 0.5;
        let t = ((azimuth - mid) / half).clamp(-1.0, 1.0);
        let tilt = s.eye_tilt.to_radians() * t;
        // The upper lid peaks towards the nose, the lower one towards the ear.
        let up = pow((1.0 - pow((t + 0.12 * (1.0 - t * t)).abs(), 2.3)).max(0.0), 0.72);
        let low = pow((1.0 - pow((t - 0.14 * (1.0 - t * t)).abs(), 2.5)).max(0.0), 0.75);
        (
            tilt + s.upper_lid.to_radians() * up,
            tilt - s.lower_lid.to_radians() * low,
        )
    }

    /// Distance to the opening between the lids, in centimetres; negative inside it.
    pub fn eye_opening(&self, e: EyePoint) -> f32 {
        let (up, low) = self.lid_margins(e.azimuth);
        let side = (e.azimuth - EYE_OUT).max(-EYE_IN - e.azimuth);
        // Near the corners the margins are steep, so the plain height difference overstates the distance.
        smax(smax(e.elevation - up, low - e.elevation, 0.05), side, 0.10) * e.radius * 0.85
    }

    /// Distance to the skin.
    pub fn skin(&self, p: Vec3) -> f32 {
        let s = &self.shape;
        let mass = self.mass(p);
        if mass > 5.0 {
            return mass - 2.6;
        }
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let r = s.eye_radius;
        let e = self.around_eye(p);
        let mut d = mass;

        // Eye sockets: a shallow hollow, with the lids wrapped round the ball in it.
        let hollow = ellipsoid(
            m,
            self.eye + Vec3::new(0.5, 0.1, r * 1.05),
            Vec3::new(r * 1.15, r * 0.95, r * 0.35),
        );
        d = smax(d, -hollow, 2.6);
        // The soft pad under the brow, which keeps the lid from standing proud.
        let pad = ellipsoid(
            m,
            self.eye + Vec3::new(-0.4, r * 0.98, r * 0.14),
            Vec3::new(3.5, 1.7, 1.7) * (r / 2.8),
        );
        d = smin(d, pad, 2.2);
        // And the top of the cheek, which meets the lower lid without a hollow.
        let under = ellipsoid(
            m,
            self.eye + Vec3::new(0.0, -r * 1.12, r * 0.10),
            // Small on purpose: any fuller and it reads as a bag under the eye.
            Vec3::new(3.3, 1.5, 1.5) * (r / 2.8).min(1.0),
        );
        d = smin(d, under, 2.4);
        let (up, low) = self.lid_margins(e.azimuth);
        let mut lid = e.radius - (r + 0.10 + 0.12 * r / 2.8);
        // The crease above the upper lid, and a soft one below the lower.
        let fold = up + 0.20 - 0.05 * e.azimuth.abs();
        lid += 0.10 * bell((e.elevation - fold) / 0.06) * smoothstep(0.85, 0.35, e.azimuth.abs());
        lid += (0.05 + 0.08 * s.age) * bell((e.elevation - low + 0.24) / 0.06) * smoothstep(0.8, 0.3, e.azimuth.abs());
        d = smin(d, lid, 1.3);

        // Nose: bridge, tip, wings and the lift between nostrils and lip.
        let n = self.nose;
        // The wings and nostrils grow with the nose.
        let big = (0.6 * s.nose_width / 0.88 + 0.4 * s.nose_tip / 1.08).max(0.4);
        // Features are worked out only near them, which halves the time to build a head.
        let nosy = m.x < 2.2 * big + 5.0 && p.z > 0.0 && p.y > n.y - 3.0 * big - 5.0 && p.y < s.eye_height + 7.0;
        if nosy {
            d = self.nose(p, m, d, big);
        }

        d = self.mouth(p, d);
        d = smin(d, self.ear(m), 0.7);

        if s.age > 0.0 {
            d += s.age * self.folds(m);
        }

        // Clear the ball and open the lids.
        d = smax(d, -(e.radius - (r + 0.03)), 0.05);
        if e.radius < r + 3.0 && e.azimuth.abs() < 1.5 {
            d = smax(d, -self.eye_opening(e), 0.12);
        }
        // The pink corner by the nose.
        let corner = self.from_eye(
            EyePoint {
                azimuth: -EYE_IN + 0.13,
                elevation: -0.06,
                radius: r + 0.02,
            },
            1.0,
        );
        smin(d, ellipsoid(m, corner, Vec3::new(0.26, 0.20, 0.16)), 0.12)
    }

    /// Adds the bridge, tip, wings and nostrils. `m` is `p` mirrored to the left side.
    fn nose(&self, p: Vec3, m: Vec3, mut d: f32, big: f32) -> f32 {
        let s = &self.shape;
        let n = self.nose;
        let tip = n + Vec3::new(0.0, 0.25 - s.nose_droop, s.nose_tip * 0.62);
        let bridge = cone(
            p,
            Vec3::new(
                0.0,
                s.eye_height + 1.4 - (1.0 - s.nose_detail) * (1.4 + 0.6 * s.nose_length),
                (self.eye.z + 0.9 + s.nose_bridge * 0.4).min(tip.z + 2.0 * s.nose_detail - 0.3),
            ),
            tip,
            0.55 * big.min(1.6),
            0.62 * big.min(1.6),
        );
        let mut nose = smin(bridge, sphere(p, tip, s.nose_tip), 1.2);
        if s.nose_detail <= 0.0 {
            return smin(d, nose, 1.7);
        }
        let big = big * (0.5 + 0.5 * s.nose_detail);
        let wing = n + Vec3::new(s.nose_width, -0.28 - 0.5 * s.nose_droop, 0.25 * big);
        nose = smin(nose, ellipsoid(m, wing, Vec3::new(0.62, 0.62, 0.85) * big), 0.55);
        d = smin(d, nose, 1.7);
        let nostril = ellipsoid(
            Quat::from_rotation_z(-0.45)
                * (m - (n + Vec3::new(s.nose_width * 0.62, 0.02 - 0.88 * big - 0.6 * s.nose_droop, 0.62 * big))),
            Vec3::ZERO,
            Vec3::new(0.20, 0.33, 0.34) * big,
        );
        smax(d, -nostril, 0.28)
    }

    fn mouth(&self, p: Vec3, face: f32) -> f32 {
        let s = &self.shape;
        let w = s.mouth_width;
        let point = |t: f32, up: f32, inset: f32| {
            let x = t * w;
            Vec3::new(x, self.mouth_y(x) + up, self.mouth_depth(x) + inset)
        };
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let (u, l) = (s.upper_lip, s.lower_lip);
        if m.x > w + 3.0 || (p.y + s.mouth_drop).abs() > 5.0 || p.z < self.mouth_z - 8.5 {
            return face;
        }
        // Parted lips: the gap is closed again by the neutral pose.
        let lip = |along: &dyn Fn(f32) -> (Vec3, f32)| {
            let mut last = along(0.0);
            (1..=8).fold(f32::MAX, |d, i| {
                let next = along(i as f32 / 8.0);
                let c = cone(m, last.0, next.0, last.1, next.1);
                last = next;
                d.min(c)
            })
        };
        let upper = lip(&|t| {
            let side = (1.0 - 0.94 * t * t).sqrt();
            let bow = 0.10 * bell((t - 0.22) / 0.20) - 0.02;
            let r = u * (0.25 + 0.75 * side);
            (
                point(t * 0.98, r * 0.85 + 0.17 * side + bow * side, -0.26 * t * t + 0.02),
                r,
            )
        });
        let lower = lip(&|t| {
            let side = (1.0 - 0.95 * t * t).sqrt();
            let r = l * (0.20 + 0.80 * side);
            (point(t * 0.98, -r * 0.85 - 0.17 * side, -0.28 * t * t + 0.02), r)
        });
        let mut d = smin(face, upper, 0.40);
        d = smin(d, lower, 0.40);
        // The hollow under the lower lip and the groove below the nose.
        let y = self.mouth_y(0.0);
        d += 0.14 * bell((p.y - (y - 1.55)) / 0.55) * bell(p.x / 1.7) * smoothstep(2.0, 5.0, p.z);
        d += 0.10 * bell(p.x / 0.30) * bell((p.y - (y + 1.45)) / 0.5) * smoothstep(2.0, 5.0, p.z);
        // Dimples where the lips end.
        d = smax(d, -sphere(m, point(1.08, 0.02, 0.30), 0.22), 0.6);

        let x = p.x / (w * 0.97);
        let beyond = (p.x.abs() - w * 0.97).max(0.0);
        let gap = (p.y - self.mouth_y(p.x)).abs() - 0.20 * (1.0 - x * x).max(0.0) + 1.5 * beyond;
        let slot = smax(gap * 0.95, self.mouth_z - 3.0 * (w / 2.45).clamp(0.65, 1.1) - p.z, 0.1);
        let k = (w / 2.45).clamp(0.65, 1.7);
        let bag = ellipsoid(
            p,
            Vec3::new(0.0, y - 0.1, self.mouth_z - 3.7 * k.min(1.1)),
            Vec3::new(3.1 * k, 2.1 * k.min(1.1), 3.0 * k.min(1.1)),
        );
        smax(d, -smin(slot, bag, 0.25), 0.16)
    }

    /// Distance from the middle to where the ears join.
    pub fn ear_x(&self) -> f32 {
        let y = -1.0;
        let mut x = 26.0;
        for _ in 0..60 {
            x -= self.mass(Vec3::new(x, y, -1.3)) * 0.8;
        }
        x + 0.1
    }

    fn ear(&self, m: Vec3) -> f32 {
        let s = self.shape.ear;
        if s <= 0.0 {
            return f32::MAX;
        }
        let q = m - Vec3::new(self.side, -1.0, -1.3);
        if q.length_squared() > (4.5 * s + 5.0) * (4.5 * s + 5.0) {
            return f32::MAX;
        }
        // Ear space: X out of the ear, Y up, Z towards the back.
        let q = Quat::from_rotation_z(0.10) * (Quat::from_rotation_y(-0.50 - 0.6 * self.shape.ear_flare) * q);
        let q = Vec3::new(q.x, q.y, -q.z) / s;
        let q = Vec3::new(q.x, q.y, q.z - 0.10 * q.y - 0.9);
        let point = self.shape.ear_point;
        let up = (q.y / 2.9).max(0.0);
        let q = Vec3::new(q.x, if q.y > 0.0 { q.y / (1.0 + 1.1 * point) } else { q.y }, q.z);
        let wide = (1.72 + 0.16 * q.y) * (1.0 - 0.42 * point * up.min(1.6));
        let mut d = ellipsoid(q, Vec3::ZERO, Vec3::new(0.62, 2.9, wide.max(0.9)));
        // The bowl inside the rim, then the inner fold and the deep hollow by the canal.
        d = smax(
            d,
            -ellipsoid(q, Vec3::new(0.62, 0.30, -0.12), Vec3::new(0.62, 2.12, 1.22)),
            0.34,
        );
        let fold = chain(
            q,
            &[
                (Vec3::new(0.12, 1.45, -0.05), 0.22),
                (Vec3::new(0.20, 0.55, 0.52), 0.28),
                (Vec3::new(0.20, -0.55, 0.50), 0.28),
                (Vec3::new(0.16, -1.25, -0.05), 0.24),
            ],
            0.3,
        );
        d = smin(d, fold, 0.3);
        d = smax(
            d,
            -ellipsoid(q, Vec3::new(0.45, -0.30, -0.42), Vec3::new(0.75, 0.85, 0.62)),
            0.3,
        );
        d = smin(
            d,
            ellipsoid(q, Vec3::new(0.30, -0.35, -1.12), Vec3::new(0.30, 0.42, 0.34)),
            0.3,
        );
        d * s
    }

    /// Lines an older face carries: from nose to mouth, across the brow and at the eyes.
    fn folds(&self, m: Vec3) -> f32 {
        let a = self.nose + Vec3::new(self.shape.nose_width + 0.7, 0.3, 0.0);
        let b = Vec3::new(self.shape.mouth_width + 1.0, -self.shape.mouth_drop - 0.2, 0.0);
        let (pa, ba) = ((m - a).truncate(), (b - a).truncate());
        let t = (pa.dot(ba) / ba.length_squared()).clamp(0.0, 1.0);
        let line = (pa - ba * t - Vec3::new(0.35 * sin(t * 3.1), 0.0, 0.0).truncate()).length();
        let front = smoothstep(2.0, 5.0, m.z);
        let mut d = 0.30 * bell(line / 0.32) * front;
        for (i, y) in [5.0f32, 6.3, 7.6].into_iter().enumerate() {
            let wave = y + 0.22 * sin(m.x * 0.9 + i as f32 * 1.7) - 0.02 * m.x * m.x;
            d += 0.085 * bell((m.y - wave) / 0.16) * front * smoothstep(6.5, 3.0, m.x);
        }
        let e = self.around_eye(m);
        if e.azimuth > 0.8 {
            let rays = 0.5 + 0.5 * cos((e.elevation + 0.05) * 24.0);
            d += 0.07 * rays * rays * rays * bell((e.azimuth - 1.25) / 0.22) * bell(e.elevation / 0.5);
        }
        d
    }

    /// Fine relief of the skin, in centimetres: pores and lip creases.
    pub fn relief(&self, p: Vec3) -> f32 {
        let lip = self.lips(p);
        let pores = 0.0040 * (worley3(p * 9.0, 11) - 0.5) * (1.0 - lip);
        let creases = 0.012 * perlin3(Vec3::new(p.x * 7.0, p.y * 0.9, p.z * 1.2), 12) * lip;
        pores + creases + 0.006 * perlin3(p * 2.2, 13)
    }

    /// How much a point belongs to the red of the lips, 0 to 1.
    pub fn lips(&self, p: Vec3) -> f32 {
        let s = &self.shape;
        let t = (p.x / (s.mouth_width * 1.02)).abs();
        if t >= 1.0 || p.z < self.mouth_z - 5.0 {
            return 0.0;
        }
        let y = p.y - self.mouth_y(p.x);
        let side = pow(1.0 - t * t, 0.62);
        let bow = 1.0 - 0.16 * bell(p.x / 0.32);
        let top = (2.0 * s.upper_lip + 0.22) * side * bow;
        let bottom = (2.0 * s.lower_lip + 0.16) * side;
        smoothstep(top + 0.09, top - 0.09, y) * smoothstep(-bottom - 0.12, -bottom + 0.12, y)
    }
}

/// The colours of a skin, linear.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Complexion {
    pub base: Vec3,
    /// What blood near the surface adds, on cheeks, nose and ears.
    pub flush: Vec3,
    pub lips: Vec3,
    pub freckles: f32,
    pub freckle_color: Vec3,
}

impl Default for Complexion {
    fn default() -> Self {
        Self {
            base: Vec3::new(0.80, 0.465, 0.32),
            flush: Vec3::new(0.74, 0.27, 0.19),
            lips: Vec3::new(0.66, 0.17, 0.14),
            freckles: 0.8,
            freckle_color: Vec3::new(0.40, 0.17, 0.085),
        }
    }
}

impl Complexion {
    /// Skin colour at a point of the sculpt.
    pub fn at(&self, head: &Head, p: Vec3) -> Vec3 {
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        let s = &head.shape;
        let front = smoothstep(1.0, 5.0, p.z);
        let cheek = bell((m - Vec3::new(s.cheek_out + 0.9, -3.9, 7.0)).length() / 3.6);
        let tip = bell((p - (head.nose + Vec3::new(0.0, 0.1, 1.6))).length() / 1.5);
        let ear = smoothstep(head.side - 0.2, head.side + 1.0, m.x);
        let mottle = 0.5 + 0.5 * perlin3(p * 0.55, 21);
        let e = head.around_eye(p);
        let lid = smoothstep(s.eye_radius + 1.1, s.eye_radius + 0.25, e.radius) * front;
        let flush = (0.10 + cheek * 0.42 + tip * 0.40 + ear * 0.55 + lid * 0.40 + 0.10 * mottle).min(0.9);
        let mut c = self.base.lerp(self.flush, flush);
        c *= 0.96 + 0.08 * (0.5 + 0.5 * perlin3(p * 3.0, 22));

        // Freckles gather over the nose and cheeks.
        let clear = smoothstep(s.eye_radius + 0.5, s.eye_radius + 2.0, e.radius);
        let bridge = bell((p.y + 3.0) / 2.0) * bell(p.x / 6.6) * front * clear;
        for (scale, seed, size) in [(1.9f32, 31u32, 0.20f32), (3.1, 32, 0.23)] {
            let d = worley3(p * scale + 0.35 * perlin3(p * 4.0, 34), seed);
            let gate = smoothstep(0.30, 0.55, bridge + 0.45 * perlin3(p * 0.9, 33));
            c = c.lerp(
                self.freckle_color,
                smoothstep(size, size * 0.35, d) * gate * self.freckles * 0.62,
            );
        }
        c = c.lerp(self.lips, head.lips(p) * 0.95);
        // A darker line where the lips meet, so that a small mouth still reads from afar.
        let t = p.x / (s.mouth_width * 1.05);
        let line = bell((p.y - head.mouth_y(p.x)) / 0.13) * smoothstep(1.0, 0.8, t.abs());
        c = c.lerp(self.lips * Vec3::new(0.55, 0.35, 0.35), 0.8 * line * front);
        let corner = head.from_eye(
            EyePoint {
                azimuth: -EYE_IN + 0.13,
                elevation: -0.06,
                radius: s.eye_radius,
            },
            1.0,
        );
        c = c.lerp(
            Vec3::new(0.72, 0.28, 0.24),
            smoothstep(0.42, 0.22, (m - corner).length()),
        );
        // The inside of the mouth is dark and red.
        let deep = smoothstep(head.mouth_depth(p.x) - 0.7, head.mouth_depth(p.x) - 1.8, p.z);
        let bag =
            bell(((p - Vec3::new(0.0, -s.mouth_drop, head.mouth_z - 3.7)) / Vec3::new(3.6, 2.8, 3.6)).length_squared());
        if p.y > -s.mouth_drop - 2.4 && p.y < -s.mouth_drop + 2.2 && m.x < 1.35 * s.mouth_width && p.z > 0.0 {
            c = c.lerp(Vec3::new(0.30, 0.055, 0.045), (deep * bag * 2.2).min(1.0));
        }
        c
    }
}

pub(crate) fn libm_asin(x: f32) -> f32 {
    let x = x.clamp(-1.0, 1.0);
    atan2(x, (1.0 - x * x).sqrt())
}
