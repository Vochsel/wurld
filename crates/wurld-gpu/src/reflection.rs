//! Choose one local plane for reflections. Selection uses the undilated map of water
//! heights, so a long river with bends and falls costs no more than a lake.
use wurld_core::{Mat4, Vec2, Vec3, Vec4};

/// Rise per metre along X and Z. Reject vertical or vanishingly narrow
/// faces, and bound the influence of a single steep lip on a reach.
pub(crate) fn water_slope(a: Vec3, b: Vec3, c: Vec3) -> Vec2 {
    let n = (b - a).cross(c - a);
    if n.y.abs() < 1e-9 {
        return Vec2::ZERO;
    }
    (Vec2::new(n.x, n.z) / -n.y).clamp_length_max(0.35)
}

#[derive(Default)]
pub(crate) struct Surfaces {
    points: Vec<(Vec3, Vec2)>,
    radius: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Mirror {
    pub plane: Vec4,
    pub strength: f32,
    pub eye: Vec3,
    pub matrix: Mat4,
}

/// Leave a border for rays deflected by ripples.
pub(crate) const OVERSCAN: f32 = 0.84;

impl Surfaces {
    /// One representative of each occupied 4 by 4 block. Before growing the bank mask,
    /// keep a sample on the water, including streams narrower than one block.
    pub fn from_grid(
        heights: &[f32],
        slopes: &[Vec2],
        side: usize,
        min: Vec2,
        size: Vec2,
        base: f32,
        dry: f32,
    ) -> Self {
        let cell = size / side as f32;
        let mut points = Vec::new();
        for z in (0..side).step_by(4) {
            for x in (0..side).step_by(4) {
                let mut sum = Vec3::ZERO;
                let mut slope = Vec2::ZERO;
                let mut level = 0.0;
                let mut count = 0;
                for j in z..z + 4 {
                    for i in x..x + 4 {
                        let h = heights[j * side + i];
                        if h > dry {
                            if count == 0 {
                                level = h;
                            }
                            sum += Vec3::new(i as f32, h - level, j as f32);
                            slope += slopes[j * side + i];
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    let c = sum / count as f32;
                    let p = min + cell * (Vec2::new(c.x, c.z) + 0.5);
                    points.push((Vec3::new(p.x, base + (c.y + level), p.y), slope / count as f32));
                }
            }
        }
        Self {
            points,
            radius: cell.length() * 2.0,
        }
    }

    /// Weight a few metres along the visible channel, so the fitted
    /// tangent moves continuously as a flight crosses cell boundaries.
    /// A flat pond retains its exact level.
    pub fn mirror(&self, eye: Vec3, view: Mat4) -> Option<Mirror> {
        let mut distance = 55.0_f32;
        let mut mass = 0.0;
        let mut anchor = Vec3::ZERO;
        let mut sum = Vec3::ZERO;
        let mut tilt = Vec2::ZERO;
        let border = self.radius * (view.row(0).truncate().length().max(view.row(1).truncate().length()) + 1.0);
        let edge = border.max(0.25);
        for &(p, gradient) in &self.points {
            let d = eye - p;
            if d.y < 0.02 || d.length_squared() > (55.0 + self.radius) * (55.0 + self.radius) {
                continue;
            }
            let clip = view * p.extend(1.0);
            let outside = clip.x.abs().max(clip.y.abs()) - 1.07 * clip.w;
            if outside >= edge || clip.w <= -self.radius {
                continue;
            }
            let near = (d.length() - self.radius).max(d.y);
            if near >= 55.0 {
                continue;
            }
            // Smooth the entry through the lens border and the far end.
            let visible = (1.0 - outside / edge).clamp(0.0, 1.0)
                * (1.0 + clip.w / self.radius.max(0.01)).clamp(0.0, 1.0)
                * ((d.y - 0.02) / 0.10).min(1.0);
            let fade = ((55.0 - near) / 8.0).min(1.0);
            let r2 = near * near + 4.0;
            let weight = (visible * fade) / (r2 * r2);
            // Accumulate about a point on the surface. A perfectly level
            // body of water then has zero vertical error even at large
            // coordinates, independently of which cells enter the frame.
            if mass == 0.0 {
                anchor = p;
            }
            mass += weight;
            sum += weight * (p - anchor);
            tilt += weight * gradient;
            distance = distance.min(55.0 - (55.0 - near) * visible);
        }
        if mass <= 0.0 || distance >= 55.0 {
            return None;
        }
        let slope = tilt / mass;
        let normal = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
        let at = anchor + sum / mass;
        let level = normal.dot(at);
        let height = normal.dot(eye - at);
        if height < 0.02 {
            return None;
        }
        // Reflect a point x by subtracting 2 n (dot(n,x) - level).
        let plane = normal.extend(-level);
        let side = (2.0 * normal).extend(0.0);
        let reflect = Mat4::IDENTITY - Mat4::from_cols(side * plane.x, side * plane.y, side * plane.z, side * plane.w);
        let expand = Mat4::from_scale(Vec3::new(OVERSCAN, OVERSCAN, 1.0));
        let t = ((55.0 - distance) / 25.0).clamp(0.0, 1.0);
        Some(Mirror {
            plane,
            strength: t * t * (3.0 - 2.0 * t),
            eye: reflect.transform_point3(eye),
            matrix: expand * view * reflect,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flying_across_a_flat_pond_keeps_its_plane_exact() {
        let side = 64;
        let base = 1728.5;
        let level = 0.0437;
        let pond = Surfaces::from_grid(
            &vec![level; side * side],
            &vec![Vec2::ZERO; side * side],
            side,
            Vec2::new(3350.0, -2310.0),
            Vec2::splat(64.0),
            base,
            -1.0,
        );
        for frame in 0..120 {
            let t = frame as f32 * 0.25;
            let eye = Vec3::new(3360.0 + t, base + 3.2 + t * 0.15, -2250.0 - t);
            let vp = crate::renderer::projection(57.0, 1.0, 0.1) * Mat4::from_translation(-eye);
            assert_eq!(pond.mirror(eye, vp).unwrap().plane, Vec3::Y.extend(-(base + level)));
        }
    }

    #[test]
    fn a_sloping_reach_meets_its_reflection_across_samples() {
        let at = |x: f32, z: f32| Vec3::new(x, 3.0 + 0.035 * x + 0.012 * z, z);
        let slope = water_slope(at(0.0, -2.0), at(2.0, -2.0), at(0.0, 1.0));
        assert!(slope.distance(Vec2::new(0.035, 0.012)) < 1e-6);
        let reach = Surfaces {
            points: (-2..=2).map(|i| (at(i as f32 * 4.0, -8.0), slope)).collect(),
            radius: 1.0,
        };
        for x in [-2.01, -1.99, 0.0, 1.99, 2.01] {
            let eye = Vec3::new(x, 5.0, 0.0);
            let vp = crate::renderer::projection(57.0, 1.0, 0.1) * Mat4::from_translation(-eye);
            let mirror = reach.mirror(eye, vp).unwrap();
            assert!((mirror.plane.dot(eye.extend(1.0)) + mirror.plane.dot(mirror.eye.extend(1.0))).abs() < 1e-5);
            for &(p, _) in &reach.points {
                assert!(mirror.plane.dot(p.extend(1.0)).abs() < 1e-5);
                let a = vp * p.extend(1.0);
                let b = mirror.matrix * p.extend(1.0);
                assert!((a.x * OVERSCAN - b.x).abs() < 1e-5);
                assert!((a.y * OVERSCAN - b.y).abs() < 1e-5);
            }
        }
        assert_eq!(water_slope(Vec3::ZERO, Vec3::Y, Vec3::Z), Vec2::ZERO);
    }

    #[test]
    fn water_selects_a_local_plane_only_on_the_visible_side() {
        let patch = Surfaces {
            points: vec![
                (Vec3::new(0.0, 3.0, -12.0), Vec2::ZERO),
                (Vec3::new(0.0, 4.5, 6.0), Vec2::ZERO),
            ],
            radius: 0.5,
        };
        let eye = Vec3::Y * 5.0;
        let vp = crate::renderer::projection(57.0, 1.0, 0.1) * Mat4::from_translation(-eye);
        let m = patch.mirror(eye, vp).unwrap();
        assert_eq!(m.eye, Vec3::Y);
        assert_eq!(m.strength, 1.0);
        // The image of a point in the water plane coincides with its camera projection.
        let p = patch.points[0].0.extend(1.0);
        let q = vp * p;
        let r = m.matrix * p;
        assert!((q.y / q.w * OVERSCAN - r.y / r.w).abs() < 1e-5);
        assert!(patch.mirror(Vec3::Y, vp).is_none());
        assert!(patch.mirror(Vec3::Y * 65.0, vp).is_none());
    }
}
