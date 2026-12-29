//! Trails: the path each particle has taken, drawn behind it.

use crate::sim::start_param;
use std::collections::BTreeMap;
use std::sync::Arc;
use wurld_core::{Geometry, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

/// Where each particle has been, oldest first, by particle `id`.
pub type History = BTreeMap<i32, Trail>;

/// One particle's trail.
#[derive(Clone, Debug, PartialEq)]
pub struct Trail {
    pub points: Vec<Vec3>,
    /// Radius of the particle, for the width at the head.
    pub radius: f32,
    pub color: Vec3,
    /// False once the particle is gone and the trail is running out.
    pub alive: bool,
}

/// Adds this frame's particles to the history. Each trail keeps its last
/// `length` places; the trail of a particle that has gone loses a place
/// per frame until it is used up.
pub fn remember(history: &History, particles: &Geometry, length: usize) -> History {
    let mut next = history.clone();
    for trail in next.values_mut() {
        trail.alive = false;
    }
    let points = particles.points();
    let (ids, radii, colors) = (
        points.get::<i32>(names::ID),
        points.get::<f32>(names::PSCALE),
        points.get::<Vec3>(names::CD),
    );
    for (i, &p) in particles.positions().iter().enumerate() {
        let id = ids.map_or(i as i32, |ids| ids[i]);
        let trail = next.entry(id).or_insert(Trail {
            points: Vec::new(),
            radius: 0.02,
            color: Vec3::ONE,
            alive: true,
        });
        trail.points.push(p);
        trail.radius = radii.map_or(0.02, |r| r[i]);
        trail.color = colors.map_or(Vec3::ONE, |c| c[i]);
        trail.alive = true;
    }
    for trail in next.values_mut() {
        let extra = trail.points.len().saturating_sub(length.max(1)) + usize::from(!trail.alive);
        trail.points.drain(..extra.min(trail.points.len()));
    }
    next.retain(|_, trail| !trail.points.is_empty());
    next
}

/// How trails are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrailKind {
    /// Lines with a `width` on their points, which renderers draw as round tubes.
    Tube,
    /// Flat strips of polygons lying across the direction `facing`.
    Ribbon { facing: Vec3 },
}

/// Draws trails: `width` times the particle's diameter at the head,
/// tapering to `taper` of that at the tail, the colour fading to `fade`.
pub fn ribbons(history: &History, kind: TrailKind, width: f32, taper: f32, fade: f32) -> Geometry {
    let mut out = Geometry::new();
    let (mut widths, mut colors) = (Vec::new(), Vec::new());
    for trail in history.values().filter(|t| t.points.len() >= 2) {
        let n = trail.points.len();
        let head = trail.radius * 2.0 * width;
        // 0 at the tail, 1 at the head.
        let along = |k: usize| k as f32 / (n - 1) as f32;
        let (wide, tint) = (
            |k: usize| head * (taper + (1.0 - taper) * along(k)),
            |k: usize| trail.color * (fade + (1.0 - fade) * along(k)),
        );
        match kind {
            TrailKind::Tube => {
                let first = out.add_points(trail.points.iter().copied());
                out.add_polyline(&(first..first + n as u32).collect::<Vec<_>>());
                widths.extend((0..n).map(wide));
                colors.extend((0..n).map(tint));
            }
            TrailKind::Ribbon { facing } => {
                let mut rows = Vec::with_capacity(n);
                for k in 0..n {
                    let direction = trail.points[(k + 1).min(n - 1)] - trail.points[k.saturating_sub(1)];
                    let side = direction
                        .cross(facing)
                        .normalize_or(direction.any_orthogonal_vector().normalize_or(Vec3::X));
                    let half = side * wide(k) * 0.5;
                    rows.push(out.add_points([trail.points[k] - half, trail.points[k] + half]));
                    colors.extend([tint(k), tint(k)]);
                }
                for pair in rows.windows(2) {
                    out.add_polygon(&[pair[0], pair[0] + 1, pair[1] + 1, pair[1]]);
                }
            }
        }
    }
    if matches!(kind, TrailKind::Tube) {
        out.points_mut().set("width", widths).expect("one width per point");
    }
    out.points_mut().set(names::CD, colors).expect("one colour per point");
    out
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "trails",
            "fx",
            "Draws the path each particle has taken over the last frames: tubes for sparks, tracers and fireworks, or flat ribbons for streamers and vapour. A trail runs out behind a particle that has died. Wire a `material` that glows for sparks and tracers.",
        )
        .input("particles", ValueType::Geometry)
        .optional_input("material", ValueType::Material)
        .param(start_param(0))
        .param(ParamDef::int("length", 12).range(2.0, 2000.0).doc("Frames of travel a trail keeps."))
        .param(ParamDef::choice("kind", &["tube", "ribbon"]).doc("`tube`: lines with a width, drawn round. `ribbon`: flat strips of polygons."))
        .param(ParamDef::float("width", 1.0).range(0.0, 100.0).doc("Width at the head, as a multiple of the particle's diameter."))
        .param(ParamDef::float("taper", 0.0).range(0.0, 1.0).doc("Width at the tail as a fraction of the head: 0 comes to a point."))
        .param(ParamDef::float("fade", 0.2).range(0.0, 1.0).doc("Brightness at the tail as a fraction of the head."))
        .param(ParamDef::vec3("facing", [0.0, 1.0, 0.0]).doc("For ribbons: the direction their flat side faces, as far as the path allows."))
        .feedback()
        .cook(|c| {
            let particles = c.get::<Arc<Geometry>>("particles")?;
            let empty = History::new();
            let history = remember(c.state::<History>().unwrap_or(&empty), &particles, c.usize("length"));
            let kind = if c.str("kind") == "ribbon" { TrailKind::Ribbon { facing: c.vec3("facing") } } else { TrailKind::Tube };
            let mut out = ribbons(&history, kind, c.f32("width"), c.f32("taper"), c.f32("fade"));
            if out.num_prims() > 0 {
                crate::particles::set_material(c, &mut out)?;
            }
            c.set_state(history);
            Ok(out.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cloud(points: &[(i32, Vec3)]) -> Geometry {
        let mut g = Geometry::from_points(points.iter().map(|p| p.1).collect());
        g.points_mut()
            .set(names::ID, points.iter().map(|p| p.0).collect::<Vec<i32>>())
            .unwrap();
        g.points_mut().set(names::PSCALE, vec![0.05f32; points.len()]).unwrap();
        g
    }

    #[test]
    fn trails_follow_grow_and_run_out() {
        let mut history = History::new();
        for frame in 0..6 {
            let x = frame as f32;
            history = remember(
                &history,
                &cloud(&[(7, Vec3::new(x, 0.0, 0.0)), (9, Vec3::new(0.0, x, 0.0))]),
                4,
            );
        }
        assert_eq!(history[&7].points, [2.0, 3.0, 4.0, 5.0].map(|x| Vec3::new(x, 0.0, 0.0)));
        // Particle 9 dies: its trail shortens by one a frame and then goes.
        for left in [3, 2, 1] {
            history = remember(&history, &cloud(&[(7, Vec3::new(6.0, 0.0, 0.0))]), 4);
            assert_eq!(history[&9].points.len(), left);
        }
        history = remember(&history, &cloud(&[(7, Vec3::new(6.0, 0.0, 0.0))]), 4);
        assert!(!history.contains_key(&9) && history[&7].points.len() == 4);
    }

    #[test]
    fn tubes_and_ribbons_taper_to_the_tail() {
        let mut history = History::new();
        for frame in 0..5 {
            history = remember(&history, &cloud(&[(1, Vec3::new(frame as f32, 1.0, 0.0))]), 8);
        }
        let tube = ribbons(&history, TrailKind::Tube, 2.0, 0.0, 0.5);
        tube.validate().unwrap();
        let widths = tube.points().get::<f32>("width").unwrap();
        assert_eq!((tube.num_prims(), widths[0], widths[4]), (1, 0.0, 0.2));
        assert!(widths.windows(2).all(|w| w[1] > w[0]));
        let ribbon = ribbons(&history, TrailKind::Ribbon { facing: Vec3::Y }, 2.0, 0.5, 1.0);
        ribbon.validate().unwrap();
        assert_eq!((ribbon.num_prims(), ribbon.num_points()), (4, 10));
        // Flat, facing up, 0.2 m wide at the head.
        assert!((0..4).all(|p| ribbon.prim_area_normal(p).normalize().y.abs() > 0.99));
        assert!((ribbon.positions()[8].distance(ribbon.positions()[9]) - 0.2).abs() < 1e-5);
    }
}
