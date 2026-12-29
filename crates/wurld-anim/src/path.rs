//! Paths: polylines to walk, drive and fly along, measured by distance.

use wurld_core::{Geometry, PrimKind, Vec3};

/// What happens when travel along a path passes its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// Stop at the end.
    Stop,
    /// Start again from the beginning.
    Loop,
    /// Turn round and come back.
    Turn,
}

impl Ends {
    pub fn from_name(name: &str) -> Self {
        match name {
            "loop" => Ends::Loop,
            "turn" => Ends::Turn,
            _ => Ends::Stop,
        }
    }
}

/// A curve through points, measured along its length.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    points: Vec<Vec3>,
    /// Distance from the start to each point.
    lengths: Vec<f32>,
    pub closed: bool,
}

impl Path {
    /// Half the distance over which the direction of travel is averaged.
    pub const SMOOTH: f32 = 0.6;

    /// A path through `points`. A closed path returns to its first point.
    pub fn new(mut points: Vec<Vec3>, closed: bool) -> Option<Self> {
        points.dedup_by(|a, b| a.distance(*b) < 1e-6);
        if closed && points.len() >= 2 {
            points.push(points[0]);
        }
        if points.len() < 2 {
            return None;
        }
        let mut lengths = vec![0.0];
        for pair in points.windows(2) {
            lengths.push(lengths[lengths.len() - 1] + pair[0].distance(pair[1]));
        }
        Some(Self {
            points,
            lengths,
            closed,
        })
    }

    /// The point `distance` metres along a smooth curve through the path's
    /// points (Catmull-Rom), for things that must not turn sharply at a
    /// corner, such as a camera on a rail. Clamped to the ends of an open path.
    pub fn smooth_at(&self, distance: f32) -> Vec3 {
        let total = self.length();
        let distance = if self.closed && total > 0.0 {
            distance.rem_euclid(total)
        } else {
            distance.clamp(0.0, total)
        };
        let last = self.points.len() - 1;
        let i = self.lengths.partition_point(|l| *l <= distance).clamp(1, last) - 1;
        let span = self.lengths[i + 1] - self.lengths[i];
        let t = if span > 0.0 {
            (distance - self.lengths[i]) / span
        } else {
            0.0
        };
        let point = |offset: isize| -> Vec3 {
            let index = i as isize + offset;
            let index = if self.closed {
                index.rem_euclid(last as isize)
            } else {
                index.clamp(0, last as isize)
            };
            self.points[index as usize]
        };
        let (p0, p1, p2, p3) = (point(-1), point(0), point(1), point(2));
        let (t2, t3) = (t * t, t * t * t);
        0.5 * (2.0 * p1
            + (p2 - p0) * t
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
            + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
    }

    /// Every curve of a geometry: polylines as open paths, polygons as closed ones.
    pub fn all(geometry: &Geometry) -> Vec<Path> {
        (0..geometry.num_prims())
            .filter_map(|prim| {
                let points = geometry
                    .prim_points(prim)
                    .iter()
                    .map(|&i| geometry.positions()[i as usize])
                    .collect();
                Path::new(points, geometry.prim_kind(prim) == PrimKind::Polygon)
            })
            .collect()
    }

    /// The first curve of a geometry, or an error for a node to return.
    pub fn first(geometry: &Geometry, input: &str) -> Result<Path, String> {
        Path::all(geometry)
            .into_iter()
            .next()
            .ok_or_else(|| format!("input `{input}` has no curve of two or more points"))
    }

    pub fn length(&self) -> f32 {
        self.lengths[self.lengths.len() - 1]
    }

    /// Folds a distance travelled into a distance along the path, and tells
    /// whether travel is currently backwards (after a turn).
    pub fn wrap(&self, distance: f32, ends: Ends) -> (f32, bool) {
        let length = self.length();
        if length <= 0.0 {
            return (0.0, false);
        }
        match ends {
            Ends::Stop => (distance.clamp(0.0, length), false),
            Ends::Loop => (distance.rem_euclid(length), false),
            Ends::Turn => {
                let d = distance.rem_euclid(2.0 * length);
                if d > length {
                    (2.0 * length - d, true)
                } else {
                    (d, false)
                }
            }
        }
    }

    /// The point at a distance along the path, on the straight segments.
    fn point_at(&self, distance: f32) -> Vec3 {
        let n = self.points.len();
        let length = self.length();
        let d = if self.closed && length > 0.0 {
            distance.rem_euclid(length)
        } else {
            distance.clamp(0.0, length)
        };
        let i = self.lengths.partition_point(|&l| l <= d).clamp(1, n - 1) - 1;
        let span = self.lengths[i + 1] - self.lengths[i];
        let t = if span > 0.0 { (d - self.lengths[i]) / span } else { 0.0 };
        self.points[i].lerp(self.points[i + 1], t)
    }

    /// Position and unit direction of travel at a distance along the path.
    /// The position stays on the path; the direction is taken across
    /// [`Path::SMOOTH`] metres, so it turns through corners instead of
    /// snapping round them.
    pub fn at(&self, distance: f32) -> (Vec3, Vec3) {
        let length = self.length();
        let d = distance.clamp(0.0, length);
        let w = Self::SMOOTH.min(length * 0.25).max(1e-4);
        let (behind, ahead) = if self.closed {
            (d - w, d + w)
        } else {
            ((d - w).max(0.0), (d + w).min(length))
        };
        let direction = (self.point_at(ahead) - self.point_at(behind)).normalize_or(Vec3::Z);
        (self.point_at(d), direction)
    }

    /// Like [`Path::at`] after [`Path::wrap`]: where something is after
    /// travelling `distance`, facing the way it is going.
    pub fn travel(&self, distance: f32, ends: Ends) -> (Vec3, Vec3) {
        let (d, backwards) = self.wrap(distance, ends);
        let (position, direction) = self.at(d);
        (position, if backwards { -direction } else { direction })
    }
}

/// The turn about Y that faces +Z along `direction`, in radians.
pub fn heading(direction: Vec3) -> f32 {
    wurld_core::math::atan2(direction.x, direction.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_measure_and_wrap() {
        let path = Path::new(vec![Vec3::ZERO, Vec3::Z * 10.0, Vec3::new(10.0, 0.0, 10.0)], false).unwrap();
        assert_eq!(path.length(), 20.0);
        let (p, d) = path.at(5.0);
        assert!((p - Vec3::Z * 5.0).length() < 1e-4 && d.z > 0.99, "{p} {d}");
        assert!(path.at(0.0).0.length() < 1e-5);
        assert!((path.at(99.0).0 - Vec3::new(10.0, 0.0, 10.0)).length() < 1e-4);
        assert_eq!(path.wrap(25.0, Ends::Stop), (20.0, false));
        assert_eq!(path.wrap(25.0, Ends::Loop), (5.0, false));
        assert_eq!(path.wrap(25.0, Ends::Turn), (15.0, true));
        assert_eq!(path.wrap(-5.0, Ends::Loop), (15.0, false));
        let (_, back) = path.travel(25.0, Ends::Turn);
        assert!(back.x < -0.9, "coming back along the second leg: {back}");
        assert!((heading(Vec3::X) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!(Path::new(vec![Vec3::ZERO, Vec3::ZERO], false).is_none());
    }

    #[test]
    fn closed_paths_and_geometry() {
        let mut geo = Geometry::new();
        geo.add_points([Vec3::ZERO, Vec3::X * 4.0, Vec3::new(4.0, 0.0, 4.0), Vec3::Z * 4.0]);
        geo.add_polygon(&[0, 1, 2, 3]);
        geo.add_polyline(&[0, 2]);
        let paths = Path::all(&geo);
        assert_eq!(paths.len(), 2);
        assert!(paths[0].closed && paths[0].length() == 16.0 && !paths[1].closed);
        // Direction is continuous across the seam of a closed path.
        let (a, b) = (paths[0].at(15.99).1, paths[0].at(0.01).1);
        assert!(a.dot(b) > 0.99, "{a} {b}");
        assert!(Path::first(&Geometry::new(), "path").unwrap_err().contains("no curve"));
    }
}
