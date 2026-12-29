//! Hard things a character wears or grows: glasses and horns.

use crate::head::Head;
use crate::sdf::{chain, cone, mesh, smin, torus};
use serde::{Deserialize, Serialize};
use wurld_core::math::sin;
use wurld_core::{Aabb, Geometry, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glasses {
    /// Radius of the rims, in centimetres.
    pub size: f32,
    pub wire: f32,
    pub color: Vec3,
}

impl Glasses {
    pub fn build(&self, head: &Head) -> Geometry {
        let e = head.eye;
        let front = e.z + head.shape.eye_radius + 1.15;
        let centre = Vec3::new(e.x.max(self.size + 0.35), e.y - 0.25, front);
        let axis = Vec3::new(0.16, -0.06, 1.0).normalize();
        let edge = centre + Vec3::new(self.size * 0.98, 0.5, -self.size * 0.16);
        let hinge = Vec3::new(head.side + 0.15, 0.9, front - 3.2);
        let ear = Vec3::new(head.side + 0.25, 0.7, -1.6);
        let f = |p: Vec3| {
            let m = Vec3::new(p.x.abs(), p.y, p.z);
            let rim = torus(m, centre, axis, self.size, self.wire);
            let inner = centre.x - self.size;
            let bridge = chain(
                m,
                &[
                    (Vec3::new(0.0, centre.y + 0.75, front + 0.15), self.wire),
                    (Vec3::new(inner + 0.12, centre.y + 0.35, front), self.wire),
                ],
                0.05,
            );
            let arm = chain(
                m,
                &[
                    (edge, self.wire * 1.1),
                    (hinge, self.wire * 1.1),
                    (ear, self.wire * 0.9),
                ],
                0.1,
            );
            smin(rim, bridge.min(arm), 0.10)
        };
        mesh(
            &f,
            Aabb::new(Vec3::new(-20.0, -7.0, -4.0), Vec3::new(20.0, 7.0, front + 2.0)),
            (self.wire * 0.55).max(0.05),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Horns {
    pub length: f32,
    pub thickness: f32,
    /// How far they curl forwards and in.
    pub curl: f32,
    pub color: Vec3,
}

impl Horns {
    pub fn build(&self, head: &Head) -> Geometry {
        let s = &head.shape;
        let base = Vec3::new(s.skull.x * 0.62, s.skull_lift + s.skull.y * 0.66, 0.5);
        let points: Vec<(Vec3, f32)> = (0..=14)
            .map(|i| {
                let t = i as f32 / 14.0;
                let a = 0.35 + self.curl * t;
                let out = Vec3::new(0.95 * sin(a + 0.6), 1.0 - 0.45 * a * t, 0.30 * a * t);
                (base + out * self.length * t, self.thickness * (1.0 - t * 0.93))
            })
            .collect();
        let f = |p: Vec3| {
            let m = Vec3::new(p.x.abs(), p.y, p.z);
            let (mut d, mut at) = (f32::MAX, 0.0);
            for (i, w) in points.windows(2).enumerate() {
                let c = cone(m, w[0].0, w[1].0, w[0].1, w[1].1);
                if c < d {
                    let ba = w[1].0 - w[0].0;
                    d = c;
                    at = i as f32 + ((m - w[0].0).dot(ba) / ba.length_squared()).clamp(0.0, 1.0);
                }
            }
            d + 0.075 * self.thickness * sin(at * 7.0) * (1.0 - at / 14.0)
        };
        let top = base.y + self.length + 2.0;
        let mut geo = mesh(
            &f,
            Aabb::new(Vec3::new(-24.0, base.y - 3.0, -8.0), Vec3::new(24.0, top, 14.0)),
            0.14,
        );
        let colors = geo
            .positions()
            .iter()
            .map(|p| self.color * (0.45 + 0.75 * ((p.y - base.y) / self.length).clamp(0.0, 1.0)))
            .collect::<Vec<Vec3>>();
        geo.points_mut().set("Cd", colors).expect("one colour per point");
        geo
    }
}
