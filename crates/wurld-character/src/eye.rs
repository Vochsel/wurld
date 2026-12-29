//! Eyes: an opaque ball with a dished iris, inside a clear wet cornea.
//!
//! Built around +Z in centimetres, one eye at the origin, so a gaze is a rotation.

use serde::{Deserialize, Serialize};
use wurld_core::math::{cos, exp, pow, sin, smoothstep};
use wurld_core::noise::{perlin3, value3};
use wurld_core::{Geometry, Vec2, Vec3};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EyeLook {
    /// Edge of the iris, in degrees from the way the eye looks.
    pub iris: f32,
    /// Pupil size as a fraction of the iris.
    pub pupil: f32,
    pub color: Vec3,
    /// Colour of the ring around the pupil.
    pub inner_color: Vec3,
    pub veins: f32,
    pub seed: u32,
}

impl Default for EyeLook {
    fn default() -> Self {
        Self {
            iris: 34.0,
            pupil: 0.42,
            color: Vec3::new(0.085, 0.20, 0.115),
            inner_color: Vec3::new(0.36, 0.19, 0.045),
            veins: 0.35,
            seed: 1,
        }
    }
}

const SEGMENTS: u32 = 128;

/// A ball of rings around +Z: `at` gives the point at a polar angle and a turn.
fn rings(angles: &[f32], at: impl Fn(f32, Vec2) -> Vec3) -> Geometry {
    let mut geo = Geometry::new();
    for &a in angles {
        for s in 0..SEGMENTS {
            let t = s as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            geo.add_point(at(a, Vec2::new(cos(t), sin(t))));
        }
    }
    for r in 0..angles.len() as u32 - 1 {
        for s in 0..SEGMENTS {
            let (a, b) = (r * SEGMENTS + s, r * SEGMENTS + (s + 1) % SEGMENTS);
            geo.add_polygon(&[a, a + SEGMENTS, b + SEGMENTS, b]);
        }
    }
    geo.compute_normals();
    geo
}

/// How far the cornea stands out at `t` iris radii from its middle, as a share of the eye's radius.
pub fn cornea_bulge(t: f32) -> f32 {
    0.055 * exp(-t * t * t * t * 0.9)
}

impl EyeLook {
    fn angles(&self) -> Vec<f32> {
        let iris = self.iris.to_radians();
        // Dense across the iris, coarse behind.
        let mut a: Vec<f32> = (0..=72).map(|i| (0.002 + 1.12 * i as f32 / 72.0) * iris).collect();
        let last = a[a.len() - 1];
        a.extend((1..=40).map(|i| last + (3.1 - last) * i as f32 / 40.0));
        a
    }

    /// The opaque ball, with its colour in `Cd`.
    pub fn ball(&self, radius: f32) -> Geometry {
        let iris = self.iris.to_radians();
        let r = radius * 0.985;
        let edge = r * cos(iris);
        let angles = self.angles();
        let mut geo = rings(&angles, |a, d| {
            let mut z = r * cos(a);
            if a < iris {
                // The iris is a shallow dish set back behind the cornea.
                let t = a / iris;
                let fibre = 0.010 * value3(Vec3::new(d.x * 16.0, d.y * 16.0, t * 2.0), self.seed);
                let dish = edge - radius * (0.045 + 0.075 * (1.0 - t * t)) + radius * fibre;
                z = dish + (z - dish) * smoothstep(0.93, 1.0, t);
            }
            let s = r * sin(a);
            Vec3::new(d.x * s, d.y * s, z)
        });
        let colors = angles
            .iter()
            .flat_map(|&a| (0..SEGMENTS).map(move |s| (a, s)))
            .map(|(a, s)| {
                let turn = s as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
                self.color_at(a / iris, Vec2::new(cos(turn), sin(turn)))
            })
            .collect::<Vec<Vec3>>();
        geo.points_mut().set("Cd", colors).expect("one colour per point");
        geo
    }

    /// Colour at `t` iris radii from the centre, in direction `d`.
    fn color_at(&self, t: f32, d: Vec2) -> Vec3 {
        let white = Vec3::new(0.80, 0.77, 0.73);
        let p = Vec3::new(d.x, d.y, 0.0);
        let fine = value3(p * 21.0 + Vec3::Z * t * 1.5, self.seed + 1);
        let coarse = value3(p * 7.0 + Vec3::Z * t * 3.0, self.seed + 2);
        let mut iris = self.color * (0.45 + 1.0 * fine) * (0.7 + 0.6 * coarse);
        let ring = self.pupil + 0.17 + 0.13 * (coarse - 0.5);
        iris = iris.lerp(
            self.inner_color * (0.55 + 0.9 * fine),
            smoothstep(ring + 0.16, ring - 0.06, t),
        );
        // The cornea gathers light from above onto the lower half.
        iris *= 1.0 + 0.9 * smoothstep(0.25, -0.9, d.y) * smoothstep(self.pupil, 0.8, t);
        // The dark ring where the iris meets the white.
        iris *= 1.0 - 0.80 * smoothstep(0.76, 0.98, t);
        let mut c = iris.lerp(
            Vec3::splat(0.002),
            smoothstep(self.pupil + 0.025, self.pupil - 0.025, t),
        );
        let mut sclera = white.lerp(Vec3::new(0.70, 0.36, 0.30), 0.30 * smoothstep(1.6, 2.7, t));
        let vein = pow(1.0 - perlin3(p * 5.0 + Vec3::Z * t * 1.4, self.seed + 3).abs(), 22.0);
        sclera = sclera.lerp(
            Vec3::new(0.62, 0.17, 0.13),
            self.veins * 0.5 * vein * smoothstep(1.3, 2.3, t),
        );
        c = c.lerp(sclera, smoothstep(0.96, 1.07, t));
        c
    }

    /// The clear shell, bulging over the iris.
    pub fn cornea(&self, radius: f32) -> Geometry {
        let iris = self.iris.to_radians();
        rings(&self.angles(), |a, d| {
            let t = a / iris;
            let s = radius * (1.0 + cornea_bulge(t));
            Vec3::new(d.x * s * sin(a), d.y * s * sin(a), s * cos(a))
        })
    }
}
