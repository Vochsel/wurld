//! Teeth, gums and tongue, in head space.

use crate::head::Head;
use crate::sdf::{chain, ellipsoid, mesh, round_box, smin};
use wurld_core::math::{sin, smoothstep};
use wurld_core::{Aabb, Geometry, Quat, Vec3};

/// Half widths of the teeth from the middle outwards: incisors, canine, molars.
const TEETH: [f32; 7] = [0.36, 0.28, 0.27, 0.27, 0.28, 0.33, 0.34];

/// One row of teeth in its gum, with colours. `upper` picks the jaw.
pub fn teeth(head: &Head, upper: bool) -> Geometry {
    let sign = if upper { 1.0 } else { -1.0 };
    let edge = head.mouth_y(0.0) + if upper { -0.16 } else { -0.22 };
    let front = head.mouth_z - if upper { 0.50 } else { 0.68 };
    let wide = (head.shape.mouth_width / 2.45).clamp(0.7, 1.5);
    let scale = wide * if upper { 1.0 } else { 0.86 };
    // The arch: a point and heading for each tooth.
    let at = |x: f32| {
        let u = x / wide;
        Vec3::new(x, 0.0, front - wide * (0.24 * u * u + 0.028 * u * u * u * u))
    };
    let mut places = Vec::new();
    let (mut x, mut last) = (0.0f32, 0.0f32);
    for (i, half) in TEETH.iter().enumerate() {
        let half = half * scale;
        let u = x / wide;
        let slope = -0.48 * u - 0.112 * u * u * u;
        let lean = 1.0 / (1.0 + slope * slope).sqrt();
        x += (last + half + if i == 0 { 0.02 } else { 0.0 }) * lean;
        last = half;
        let u = x / wide;
        let slope = -0.48 * u - 0.112 * u * u * u;
        let tall = [0.56, 0.49, 0.53, 0.45, 0.42, 0.40, 0.38][i] * if upper { 1.0 } else { 0.8 };
        places.push((at(x), wurld_core::math::atan2(-slope, 1.0), half, tall, i));
    }
    let gum: Vec<(Vec3, f32)> = (0..=6)
        .map(|i| {
            let x = i as f32 / 6.0 * places[6].0.x;
            (at(x) + Vec3::new(0.0, edge + sign * 1.30, -0.85), 0.42)
        })
        .collect();
    let tooth = |p: Vec3| {
        let m = Vec3::new(p.x.abs(), p.y, p.z);
        places.iter().fold(f32::MAX, |d, &(c, yaw, half, tall, i)| {
            let q = Quat::from_rotation_y(-yaw) * (m - Vec3::new(c.x, edge + sign * tall, c.z));
            let up = q.y * sign;
            // Narrower at the gum, thin at the biting edge.
            let taper = 1.0 - 0.10 * smoothstep(-0.2, 0.6, up);
            let deep = if i < 3 {
                0.13 + 0.10 * smoothstep(-tall, 0.3, up)
            } else {
                0.30
            };
            let round = if i < 3 { 0.09 } else { 0.14 };
            d.min(round_box(
                q,
                Vec3::new(0.0, 0.0, -deep),
                Vec3::new((half - 0.012) * taper, tall, deep),
                round,
            ))
        })
    };
    let f = |p: Vec3| smin(tooth(p), chain(Vec3::new(p.x.abs(), p.y, p.z), &gum, 0.1), 0.05);
    let bounds = Aabb::new(
        Vec3::new(-3.4 * wide, edge - 2.1, front - 4.8 * wide),
        Vec3::new(3.4 * wide, edge + 2.1, front + 0.5),
    );
    let mut geo = mesh(&f, bounds, 0.055);
    let colors = geo
        .positions()
        .iter()
        .map(|p| {
            let up = (p.y - edge) * sign;
            let line = 0.88 + 0.06 * sin(p.x * 9.0);
            let ivory = Vec3::new(0.80, 0.75, 0.65) * (0.85 + 0.15 * smoothstep(3.0, 0.5, p.x.abs()));
            ivory.lerp(Vec3::new(0.62, 0.21, 0.19), smoothstep(line - 0.05, line + 0.05, up))
        })
        .collect::<Vec<Vec3>>();
    geo.points_mut().set("Cd", colors).expect("one colour per point");
    geo
}

/// The tongue at rest behind the lower teeth.
pub fn tongue(head: &Head) -> Geometry {
    let y = head.mouth_y(0.0) - 0.95;
    let z = head.mouth_z - 3.6;
    let f = |p: Vec3| {
        let groove = 0.10 * smoothstep(0.35, 0.0, p.x.abs()) * smoothstep(y - 0.2, y + 0.4, p.y);
        ellipsoid(p, Vec3::new(0.0, y - 0.10 * (p.z - z), z), Vec3::new(1.55, 0.52, 2.3)) + groove
    };
    let mut geo = mesh(
        &f,
        Aabb::new(Vec3::new(-2.0, y - 1.2, z - 3.0), Vec3::new(2.0, y + 1.2, z + 3.0)),
        0.09,
    );
    let n = geo.num_points();
    geo.points_mut()
        .set("Cd", vec![Vec3::new(0.58, 0.19, 0.17); n])
        .expect("one colour per point");
    geo
}
