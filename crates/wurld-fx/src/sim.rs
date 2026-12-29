//! What every simulation node shares.

use wurld_anim::ground::Ground;
use wurld_core::{Aabb, Geometry, Vec3, names};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, ParamSpec, ValueType};

/// The `start_frame` parameter every simulation has.
pub(crate) fn start_param(default: i64) -> ParamDef {
    ParamDef::int("start_frame", default)
        .doc("Frame the simulation starts from. Use a negative frame to give it time to settle before the film begins.")
}

/// A `time` parameter in seconds that follows the film unless it is set,
/// for effects that are worked out directly instead of simulated.
pub(crate) fn time_param() -> ParamDef {
    let mut param = ParamDef::float("time", 0.0)
        .doc("Seconds into the effect. The default follows the film; set a number to hold a moment, or an expression such as `=$T - 2` to start it later.");
    param.default = ParamSpec::Expr("$T".to_owned());
    param
}

/// Seconds in one frame.
pub(crate) fn frame_seconds(c: &Cook) -> f32 {
    (1.0 / c.fps().max(1.0)) as f32
}

/// Adds the optional `ground` input and the `floor` level used without one.
pub(crate) fn ground_inputs(def: NodeDef) -> NodeDef {
    def.optional_input("ground", ValueType::Any).param(
        ParamDef::float("floor", 0.0)
            .doc("Height of a level floor, in metres, used when nothing is wired into `ground`."),
    )
}

/// The ground of a node made with [`ground_inputs`]: a height field, a
/// field of heights or a mesh if one is wired, else the level floor.
pub(crate) fn ground(c: &Cook) -> Result<Ground, CookError> {
    Ok(Ground::from_value(c.value("ground"), c.f32("floor"))?)
}

/// Something solid that is not the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Collider {
    Sphere { centre: Vec3, radius: f32 },
    Box(Aabb),
}

impl Collider {
    /// The colliders a geometry stands for: a sphere for each point of a
    /// cloud of bare points with `pscale`, otherwise the box around it.
    pub fn from_geometry(geometry: &Geometry) -> Vec<Collider> {
        if geometry.num_prims() == 0
            && geometry.instances.is_empty()
            && let Some(radii) = geometry.points().get::<f32>(names::PSCALE)
        {
            return geometry
                .positions()
                .iter()
                .zip(radii)
                .map(|(&centre, &radius)| Collider::Sphere { centre, radius })
                .collect();
        }
        let bounds = geometry.bounds();
        if bounds.is_empty() {
            Vec::new()
        } else {
            vec![Collider::Box(bounds)]
        }
    }

    /// If a ball of `radius` at `p` touches the collider: the nearest place
    /// outside it for the ball's centre, and the surface normal there.
    pub fn push_out(&self, p: Vec3, radius: f32) -> Option<(Vec3, Vec3)> {
        match *self {
            Collider::Sphere { centre, radius: r } => {
                let offset = p - centre;
                let distance = offset.length();
                (distance < r + radius).then(|| {
                    let normal = if distance > 1e-6 { offset / distance } else { Vec3::Y };
                    (centre + normal * (r + radius), normal)
                })
            }
            Collider::Box(bounds) => {
                let (min, max) = (bounds.min - Vec3::splat(radius), bounds.max + Vec3::splat(radius));
                if p.cmplt(min).any() || p.cmpgt(max).any() {
                    return None;
                }
                // Out through the nearest face.
                let mut best = (f32::INFINITY, Vec3::Y, p);
                for axis in 0..3 {
                    for (wall, sign) in [(min[axis], -1.0), (max[axis], 1.0)] {
                        let depth = (p[axis] - wall).abs();
                        if depth < best.0 {
                            let mut normal = Vec3::ZERO;
                            normal[axis] = sign;
                            let mut out = p;
                            out[axis] = wall;
                            best = (depth, normal, out);
                        }
                    }
                }
                Some((best.2, best.1))
            }
        }
    }
}

/// The colliders of an optional `collider` input.
pub(crate) fn colliders(c: &Cook) -> Result<Vec<Collider>, CookError> {
    Ok(c.opt::<std::sync::Arc<Geometry>>("collider")?
        .map(|g| Collider::from_geometry(&g))
        .unwrap_or_default())
}

/// A unit vector within `spread` radians of `axis`, from two random numbers.
pub(crate) fn cone(axis: Vec3, spread: f32, u: f32, v: f32) -> Vec3 {
    let axis = axis.normalize_or(Vec3::Y);
    let cos_max = wurld_core::math::cos(spread.clamp(0.0, std::f32::consts::PI));
    let z = 1.0 - u * (1.0 - cos_max);
    let r = (1.0 - z * z).max(0.0).sqrt();
    let phi = v * std::f32::consts::TAU;
    let (a, b) = axis.any_orthonormal_pair();
    (a * wurld_core::math::cos(phi) + b * wurld_core::math::sin(phi)) * r + axis * z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colliders_push_balls_out() {
        let ball = Collider::Sphere {
            centre: Vec3::ZERO,
            radius: 1.0,
        };
        assert_eq!(ball.push_out(Vec3::new(0.0, 2.0, 0.0), 0.1), None);
        let (p, n) = ball.push_out(Vec3::new(0.0, 0.5, 0.0), 0.1).unwrap();
        assert!((p.y - 1.1).abs() < 1e-5 && n == Vec3::Y);
        let slab = Collider::Box(Aabb::new(Vec3::splat(-1.0), Vec3::splat(1.0)));
        let (p, n) = slab.push_out(Vec3::new(0.9, 0.0, 0.2), 0.05).unwrap();
        assert!((p.x - 1.05).abs() < 1e-5 && n == Vec3::X);
        assert_eq!(slab.push_out(Vec3::new(1.2, 0.0, 0.0), 0.05), None);
    }

    #[test]
    fn cones_stay_within_their_spread() {
        for i in 0..200 {
            let d = cone(
                Vec3::new(1.0, 1.0, 0.0),
                0.3,
                wurld_core::hash::rand01(1, i),
                wurld_core::hash::rand01(2, i),
            );
            assert!((d.length() - 1.0).abs() < 1e-4);
            assert!(d.dot(Vec3::new(1.0, 1.0, 0.0).normalize()) >= wurld_core::math::cos(0.3) - 1e-4);
        }
    }
}
