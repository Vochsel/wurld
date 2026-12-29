//! Reading curves and outlines out of geometry, and the plain maths on them
//! that the curve, terrain, scatter and water nodes share.

use wurld_core::{AttribClass, Geometry, PrimKind, Vec2, Vec3};
use wurld_graph::CookError;

/// The ground-plane part of a position: (x, z).
pub(crate) fn xz(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}

/// One primitive of a geometry as a list of positions. A polygon is a closed
/// outline; a polyline is open.
#[derive(Clone, Debug)]
pub(crate) struct Shape {
    pub prim: usize,
    pub closed: bool,
    pub points: Vec<Vec3>,
    /// The `width` of the shape in metres, if the geometry carries one: the
    /// mean of the point attribute, else the primitive attribute.
    pub width: Option<f32>,
}

impl Shape {
    pub fn flat(&self) -> Vec<Vec2> {
        self.points.iter().map(|&p| xz(p)).collect()
    }
}

/// Every primitive with at least two points, in order.
pub(crate) fn shapes(geo: &Geometry) -> Vec<Shape> {
    let positions = geo.positions();
    let point_width = geo.points().get::<f32>("width");
    let prim_width = geo.prims().get::<f32>("width");
    (0..geo.num_prims())
        .filter(|&prim| geo.prim_points(prim).len() >= 2)
        .map(|prim| {
            let indices = geo.prim_points(prim);
            let width = match (point_width, prim_width) {
                (Some(w), _) => Some(indices.iter().map(|&i| w[i as usize]).sum::<f32>() / indices.len() as f32),
                (None, Some(w)) => Some(w[prim]),
                (None, None) => None,
            };
            Shape {
                prim,
                closed: geo.prim_kind(prim) == PrimKind::Polygon,
                points: indices.iter().map(|&i| positions[i as usize]).collect(),
                width,
            }
        })
        .collect()
}

/// A new geometry of the given shapes, one per entry, each carrying the
/// primitive attributes of the input primitive it came from. Materials and
/// detail attributes are kept; point attributes other than `P` are not.
pub(crate) fn rebuild(input: &Geometry, shapes: Vec<(usize, bool, Vec<Vec3>)>) -> Result<Geometry, CookError> {
    let mut geo = Geometry::new();
    let mut sources = Vec::with_capacity(shapes.len());
    for (prim, closed, points) in shapes {
        if points.len() < 2 {
            continue;
        }
        let first = geo.add_points(points.iter().copied());
        let indices: Vec<u32> = (first..first + points.len() as u32).collect();
        geo.add_prim(if closed { PrimKind::Polygon } else { PrimKind::Polyline }, &indices);
        sources.push(prim as u32);
    }
    *geo.attribs_mut(AttribClass::Prim) = input.prims().gather(&sources);
    *geo.attribs_mut(AttribClass::Detail) = input.attribs(AttribClass::Detail).clone();
    geo.materials = input.materials.clone();
    Ok(geo)
}

/// Length of a path in metres.
pub(crate) fn length(points: &[Vec3], closed: bool) -> f32 {
    let open: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    match (closed, points.first(), points.last()) {
        (true, Some(a), Some(b)) => open + a.distance(*b),
        _ => open,
    }
}

/// Corner cutting (Chaikin): each pass replaces every corner by two points a
/// quarter of the way along its edges. Open paths keep their end points.
pub(crate) fn chaikin(points: &[Vec3], iterations: usize, closed: bool) -> Vec<Vec3> {
    let mut current = points.to_vec();
    for _ in 0..iterations {
        let n = current.len();
        if n < 3 {
            break;
        }
        let mut next = Vec::with_capacity(n * 2 + 2);
        if closed {
            for i in 0..n {
                let (a, b) = (current[i], current[(i + 1) % n]);
                next.push(a.lerp(b, 0.25));
                next.push(a.lerp(b, 0.75));
            }
        } else {
            next.push(current[0]);
            for i in 0..n - 1 {
                let (a, b) = (current[i], current[i + 1]);
                if i > 0 {
                    next.push(a.lerp(b, 0.25));
                }
                if i < n - 2 {
                    next.push(a.lerp(b, 0.75));
                }
            }
            next.push(current[n - 1]);
        }
        current = next;
    }
    current
}

/// Points evenly spaced along a path, about `spacing` metres apart. An open
/// path keeps both ends; a closed one keeps its first point.
pub(crate) fn resample(points: &[Vec3], closed: bool, spacing: f32) -> Vec<Vec3> {
    let total = length(points, closed);
    if points.len() < 2 || total <= 0.0 || spacing <= 0.0 {
        return points.to_vec();
    }
    let segments = ((total / spacing).round() as usize).max(if closed { 3 } else { 1 });
    resample_count(points, closed, segments)
}

/// Like [`resample`], with the number of segments given.
pub(crate) fn resample_count(points: &[Vec3], closed: bool, segments: usize) -> Vec<Vec3> {
    let total = length(points, closed);
    let n = points.len();
    if n < 2 || total <= 0.0 || segments == 0 {
        return points.to_vec();
    }
    let step = total / segments as f32;
    let count = if closed { segments } else { segments + 1 };
    let edges = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(count);
    let (mut edge, mut walked) = (0, 0.0);
    for k in 0..count {
        let target = k as f32 * step;
        loop {
            let (a, b) = (points[edge], points[(edge + 1) % n]);
            let span = a.distance(b);
            if target <= walked + span || edge == edges - 1 {
                let t = if span > 0.0 {
                    ((target - walked) / span).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                out.push(a.lerp(b, t));
                break;
            }
            walked += span;
            edge += 1;
        }
    }
    if !closed {
        out[count - 1] = points[n - 1];
    }
    out
}

/// Distance in metres on the ground plane from `p` to a path, with the
/// fraction along the nearest segment: (distance, segment index, t).
pub(crate) fn nearest_on_path(path: &[Vec2], closed: bool, p: Vec2) -> (f32, usize, f32) {
    let n = path.len();
    let edges = if closed { n } else { n.saturating_sub(1) };
    let mut best = (f32::MAX, 0, 0.0);
    for i in 0..edges {
        let (a, b) = (path[i], path[(i + 1) % n]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
        let d = (a + ab * t).distance_squared(p);
        if d < best.0 {
            best = (d, i, t);
        }
    }
    if n == 1 {
        best = (path[0].distance_squared(p), 0, 0.0);
    }
    (best.0.sqrt(), best.1, best.2)
}

/// Twice the shoelace area in (x, z). Negative for an outline that winds
/// anticlockwise seen from above, the winding of a face that looks up.
pub(crate) fn signed_area2(outline: &[Vec2]) -> f32 {
    let n = outline.len();
    (0..n).map(|i| outline[i].perp_dot(outline[(i + 1) % n])).sum()
}

/// The centroid of an outline's corners.
pub(crate) fn centroid(points: &[Vec3]) -> Vec3 {
    points.iter().copied().sum::<Vec3>() / points.len().max(1) as f32
}

/// Triangulates a simple outline (it may be concave) by ear clipping.
/// Triangles index into `outline` and all face up (+Y) on the ground plane.
pub(crate) fn ear_clip(outline: &[Vec2]) -> Vec<[u32; 3]> {
    let n = outline.len();
    if n < 3 {
        return Vec::new();
    }
    // Work on an order that faces up: negative shoelace area in (x, z).
    let mut ring: Vec<u32> = (0..n as u32).collect();
    if signed_area2(outline) > 0.0 {
        ring.reverse();
    }
    let turn = |a: u32, b: u32, c: u32| {
        let (a, b, c) = (outline[a as usize], outline[b as usize], outline[c as usize]);
        (b - a).perp_dot(c - a)
    };
    let mut triangles = Vec::with_capacity(n - 2);
    while ring.len() > 3 {
        let m = ring.len();
        let mut clipped = false;
        // First pass takes true ears; the second gives up on emptiness, so a
        // degenerate outline still ends with a full set of triangles.
        'search: for strict in [true, false] {
            for i in 0..m {
                let (a, b, c) = (ring[(i + m - 1) % m], ring[i], ring[(i + 1) % m]);
                let area = turn(a, b, c);
                if area > 0.0 {
                    continue; // a reflex corner
                }
                if strict {
                    if area == 0.0 {
                        continue;
                    }
                    let inside = ring.iter().any(|&p| {
                        p != a
                            && p != b
                            && p != c
                            && outline[p as usize] != outline[a as usize]
                            && outline[p as usize] != outline[b as usize]
                            && outline[p as usize] != outline[c as usize]
                            && turn(a, b, p) <= 0.0
                            && turn(b, c, p) <= 0.0
                            && turn(c, a, p) <= 0.0
                    });
                    if inside {
                        continue;
                    }
                }
                if area != 0.0 {
                    triangles.push([a, b, c]);
                }
                ring.remove(i);
                clipped = true;
                break 'search;
            }
        }
        if !clipped {
            // Every corner is reflex: the outline crosses itself. Drop a point.
            ring.pop();
        }
    }
    if turn(ring[0], ring[1], ring[2]) != 0.0 {
        triangles.push([ring[0], ring[1], ring[2]]);
    }
    triangles
}

/// Parses shape literals: numbers separated by spaces, commas or brackets,
/// two (`x z`) or three (`x y z`) per point; `;` starts another shape.
/// JSON such as `[[0, 1], [2, 3]]` can be pasted as it is.
pub(crate) fn parse_shapes(text: &str, three: bool, y: f32) -> Result<Vec<Vec<Vec3>>, String> {
    let per_point = if three { 3 } else { 2 };
    let mut shapes = Vec::new();
    for (index, part) in text.split(';').enumerate() {
        let mut numbers = Vec::new();
        for token in part.split(|c: char| c.is_whitespace() || matches!(c, ',' | '[' | ']' | '(' | ')')) {
            if token.is_empty() {
                continue;
            }
            let value: f32 = token
                .parse()
                .map_err(|_| format!("`{token}` in shape {} is not a number", index + 1))?;
            if !value.is_finite() {
                return Err(format!("`{token}` in shape {} is not finite", index + 1));
            }
            numbers.push(value);
        }
        if numbers.is_empty() {
            continue;
        }
        if numbers.len() % per_point != 0 {
            return Err(format!(
                "shape {} has {} numbers, which is not a multiple of {per_point}",
                index + 1,
                numbers.len()
            ));
        }
        shapes.push(
            numbers
                .chunks_exact(per_point)
                .map(|c| {
                    if three {
                        Vec3::new(c[0], c[1], c[2])
                    } else {
                        Vec3::new(c[0], y, c[1])
                    }
                })
                .collect(),
        );
    }
    Ok(shapes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaikin_keeps_ends_and_rounds_corners() {
        let corner = [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0)];
        let open = chaikin(&corner, 2, false);
        assert_eq!((open[0], *open.last().unwrap()), (corner[0], corner[2]));
        assert!(open.len() > 5 && open.iter().all(|p| p.distance(Vec3::X) > 0.1));
        let closed = chaikin(&corner, 1, true);
        assert_eq!(closed.len(), 6);
    }

    #[test]
    fn resample_is_even() {
        let path = [Vec3::ZERO, Vec3::new(3.0, 0.0, 0.0), Vec3::new(3.0, 0.0, 7.0)];
        let even = resample(&path, false, 1.0);
        assert_eq!(even.len(), 11);
        assert_eq!((even[0], even[10]), (path[0], path[2]));
        for pair in even.windows(2) {
            assert!((pair[0].distance(pair[1]) - 1.0).abs() < 0.3);
        }
        let ring = resample(
            &[Vec3::ZERO, Vec3::X * 4.0, Vec3::new(4.0, 0.0, 4.0), Vec3::Z * 4.0],
            true,
            2.0,
        );
        assert_eq!(ring.len(), 8);
    }

    #[test]
    fn ear_clipping_fills_a_concave_outline_facing_up() {
        // An L shape, wound either way.
        let mut l: Vec<Vec2> = [(0, 0), (4, 0), (4, 1), (1, 1), (1, 4), (0, 4)]
            .iter()
            .map(|&(x, z)| Vec2::new(x as f32, z as f32))
            .collect();
        for _ in 0..2 {
            let triangles = ear_clip(&l);
            assert_eq!(triangles.len(), 4);
            let mut area = 0.0;
            for [a, b, c] in &triangles {
                let (a, b, c) = (l[*a as usize], l[*b as usize], l[*c as usize]);
                let twice = (b - a).perp_dot(c - a);
                assert!(twice < 0.0, "triangles face up");
                area -= twice / 2.0;
            }
            assert!((area - 7.0).abs() < 1e-4, "area {area}");
            l.reverse();
        }
    }

    #[test]
    fn literals_parse_plain_and_json() {
        let shapes = parse_shapes("0 1, 2 3; [[4, 5], [6, 7], [8, 9]]", false, 2.0).unwrap();
        assert_eq!(shapes.len(), 2);
        assert_eq!(shapes[1][2], Vec3::new(8.0, 2.0, 9.0));
        assert_eq!(
            parse_shapes("1 2 3", true, 0.0).unwrap()[0][0],
            Vec3::new(1.0, 2.0, 3.0)
        );
        assert!(parse_shapes("1 2 3", false, 0.0).unwrap_err().contains("multiple of 2"));
        assert!(parse_shapes("1 x", false, 0.0).unwrap_err().contains("`x`"));
    }
}
