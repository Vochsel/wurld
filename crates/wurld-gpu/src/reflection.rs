//! Choose one local plane for reflections. Selection uses the undilated map of water
//! heights, so a long river with bends and falls costs no more than a lake.
use wurld_core::{Mat4, Vec2, Vec3};

#[derive(Default)]
pub(crate) struct Surfaces {
    points: Vec<Vec3>,
    radius: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Mirror {
    pub level: f32,
    pub strength: f32,
    pub eye: Vec3,
    pub matrix: Mat4,
}

/// Leave a border for rays deflected by ripples.
pub(crate) const OVERSCAN: f32 = 0.84;

impl Surfaces {
    /// One representative of each occupied 4 by 4 block. Before growing the bank mask,
    /// keep a sample on the water, including streams narrower than one block.
    pub fn from_grid(heights: &[f32], side: usize, min: Vec2, size: Vec2, base: f32, dry: f32) -> Self {
        let cell = size / side as f32;
        let mut points = Vec::new();
        for z in (0..side).step_by(4) {
            for x in (0..side).step_by(4) {
                let mut sum = Vec3::ZERO;
                let mut count = 0;
                for j in z..z + 4 {
                    for i in x..x + 4 {
                        let h = heights[j * side + i];
                        if h > dry {
                            sum += Vec3::new(i as f32, h, j as f32);
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    let c = sum / count as f32;
                    let p = min + cell * (Vec2::new(c.x, c.z) + 0.5);
                    points.push(Vec3::new(p.x, c.y + base, p.y));
                }
            }
        }
        Self {
            points,
            radius: cell.length() * 2.0,
        }
    }

    /// Only pay for a mirror when looking towards nearby water. Ease out before switching
    /// entirely to screen-space rays. Height differences are tested again per fragment.
    pub fn mirror(&self, eye: Vec3, view: Mat4) -> Option<Mirror> {
        let mut distance = 55.0;
        let mut level = None;
        let border = self.radius * view.row(0).truncate().length().max(view.row(1).truncate().length()) + self.radius;
        for &p in &self.points {
            let d = eye - p;
            if d.y < 0.02 || d.y >= distance || d.length_squared() > (distance + self.radius) * (distance + self.radius)
            {
                continue;
            }
            let clip = view * p.extend(1.0);
            if clip.x.abs().max(clip.y.abs()) > 1.07 * clip.w + border || clip.w < -self.radius {
                continue;
            }
            let near = (d.length() - self.radius).max(d.y);
            if near < distance {
                distance = near;
                level = Some(p.y);
            }
        }
        let level = level?;
        let mut reflect = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
        reflect.w_axis.y = 2.0 * level;
        let expand = Mat4::from_scale(Vec3::new(OVERSCAN, OVERSCAN, 1.0));
        let t = ((55.0 - distance) / 25.0).clamp(0.0, 1.0);
        Some(Mirror {
            level,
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
    fn water_selects_a_local_plane_only_on_the_visible_side() {
        let patch = Surfaces {
            points: vec![Vec3::new(0.0, 3.0, -12.0), Vec3::new(0.0, 4.5, 6.0)],
            radius: 0.5,
        };
        let eye = Vec3::Y * 5.0;
        let vp = crate::renderer::projection(57.0, 1.0, 0.1) * Mat4::from_translation(-eye);
        let m = patch.mirror(eye, vp).unwrap();
        assert_eq!(m.eye, Vec3::Y);
        assert_eq!(m.strength, 1.0);
        // The image of a point in the water plane coincides with its camera projection.
        let p = patch.points[0].extend(1.0);
        let q = vp * p;
        let r = m.matrix * p;
        assert!((q.y / q.w * OVERSCAN - r.y / r.w).abs() < 1e-5);
        assert!(patch.mirror(Vec3::Y, vp).is_none());
        assert!(patch.mirror(Vec3::Y * 65.0, vp).is_none());
    }
}
