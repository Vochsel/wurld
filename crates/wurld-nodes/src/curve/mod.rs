//! Curves: polylines and outlines, and surfaces built along them.
//!
//! A curve is geometry made of polylines (open) and polygons (closed
//! outlines). On the ground, curves are read in plan: x and z place them, and
//! y is the elevation where a node uses one. A `width` attribute in metres, on
//! points or primitives, travels with a curve to the nodes that carve, mask
//! or fill along it.

pub(crate) mod shapes;

use shapes::{Shape, chaikin, ear_clip, parse_shapes, rebuild, resample, resample_count, signed_area2, xz};
use std::f32::consts::TAU;
use wurld_core::hash::rand01;
use wurld_core::math::{atan2, cos, exp, ln, sin, smoothstep};
use wurld_core::noise::perlin2;
use wurld_core::{AttribClass, Geometry, PrimKind, Vec2, Vec3, names};
use wurld_graph::{Cook, CookResult, NodeDef, ParamDef, Registry, ValueType};

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new("line", "curve", "A straight polyline between two positions.")
            .param(ParamDef::vec3("from", [0.0; 3]).doc("Start, in metres."))
            .param(ParamDef::vec3("to", [0.0, 1.0, 0.0]).doc("End, in metres."))
            .param(
                ParamDef::int("points", 2)
                    .range(2.0, 256.0)
                    .doc("Number of points, evenly spaced."),
            )
            .cook(|c| {
                let (from, to, count) = (c.vec3("from"), c.vec3("to"), c.usize("points").max(2));
                let mut geo = Geometry::new();
                let first = geo.add_points((0..count).map(|i| from.lerp(to, i as f32 / (count - 1) as f32)));
                geo.add_polyline(&(first..first + count as u32).collect::<Vec<_>>());
                Ok(geo.into())
            }),
    );
    registry.add(
        NodeDef::new(
            "curve",
            "curve",
            "Polylines or polygons written out as numbers: a path, an outline, a camera track.",
        )
        .param(ParamDef::string("points", "0 0, 1 0").doc(
            "The points: numbers separated by spaces or commas, two or three per point. `;` starts another shape. JSON lists such as `[[0, 1], [2, 3]]` can be pasted as they are.",
        ))
        .param(ParamDef::choice("components", &["xz", "xyz"]).doc("`xz` reads pairs on the ground plane at height `y`; `xyz` reads triples."))
        .param(ParamDef::float("y", 0.0).doc("Height of `xz` points, in metres."))
        .param(ParamDef::bool("closed", false).doc("Make each shape a polygon (a closed outline) instead of a polyline. Outlines are stored facing up."))
        .param(ParamDef::float("width", 0.0).range(0.0, 50.0).doc("If above 0, stored as the primitive attribute `width` in metres."))
        .cook(|c| {
            let closed = c.bool("closed");
            let mut geo = Geometry::new();
            for mut points in parse_shapes(c.str("points"), c.str("components") == "xyz", c.f32("y"))? {
                if points.len() < if closed { 3 } else { 2 } {
                    return Err(format!("a shape has only {} points", points.len()).into());
                }
                if closed && signed_area2(&points.iter().map(|&p| xz(p)).collect::<Vec<_>>()) > 0.0 {
                    points.reverse();
                }
                let first = geo.add_points(points.iter().copied());
                let indices: Vec<u32> = (first..first + points.len() as u32).collect();
                geo.add_prim(if closed { PrimKind::Polygon } else { PrimKind::Polyline }, &indices);
            }
            if geo.num_prims() == 0 {
                return Err("`points` holds no shape".into());
            }
            set_width(&mut geo, c.f32("width"))?;
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "curve_chaikin",
            "curve",
            "Rounds the corners of curves by corner cutting. Open curves keep their ends. Primitive attributes are kept; point attributes other than `P` are not.",
        )
        .input("curve", ValueType::Geometry)
        .param(ParamDef::int("iterations", 2).range(0.0, 6.0).doc("Passes. Each doubles the number of points."))
        .cook(|c| {
            let curve = c.geometry("curve")?;
            let iterations = c.usize("iterations").min(10);
            let out = shapes::shapes(&curve)
                .into_iter()
                .map(|s| (s.prim, s.closed, chaikin(&s.points, iterations, s.closed)))
                .collect();
            Ok(rebuild(&curve, out)?.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "curve_resample",
            "curve",
            "Replaces the points of each curve by points evenly spaced along it. Primitive attributes are kept; point attributes other than `P` are not.",
        )
        .input("curve", ValueType::Geometry)
        .param(ParamDef::float("spacing", 1.0).range(0.01, 100.0).doc("Distance between points in metres, rounded so the ends are kept. Used when `count` is 0."))
        .param(ParamDef::int("count", 0).range(0.0, 1000.0).doc("Number of segments per curve. 0 uses `spacing`."))
        .cook(|c| {
            let curve = c.geometry("curve")?;
            let (spacing, count) = (c.f32("spacing"), c.usize("count"));
            if count == 0 && spacing <= 0.0 {
                return Err("`spacing` must be above 0".into());
            }
            let out = shapes::shapes(&curve)
                .into_iter()
                .map(|s| {
                    let points = match count {
                        0 => resample(&s.points, s.closed, spacing),
                        n => resample_count(&s.points, s.closed, n),
                    };
                    (s.prim, s.closed, points)
                })
                .collect();
            Ok(rebuild(&curve, out)?.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "curve_meander",
            "curve",
            "A river line that wanders from one position to another: a sine of the given wavelength, bent by slower and faster swings.",
        )
        .param(ParamDef::vec3("from", [0.0, 0.0, -500.0]).doc("Where the river starts (upstream)."))
        .param(ParamDef::vec3("to", [0.0, 0.0, 500.0]).doc("Where it ends. Heights between are a straight fall."))
        .param(ParamDef::float("amplitude", 40.0).range(0.0, 500.0).doc("How far the line swings to either side, in metres."))
        .param(ParamDef::float("wavelength", 300.0).range(10.0, 5000.0).doc("Length of one full meander, in metres."))
        .param(ParamDef::float("irregularity", 0.5).range(0.0, 1.0).doc("0 is a pure sine; 1 mixes in long swings and noise of equal strength."))
        .param(ParamDef::float("spacing", 10.0).range(0.5, 200.0).doc("Distance between points along the straight line, in metres."))
        .param(ParamDef::bool("pin_ends", true).doc("Ease the swing to nothing at both ends, so the line passes through `from` and `to`."))
        .param(ParamDef::float("width", 0.0).range(0.0, 200.0).doc("If above 0, stored as the primitive attribute `width` in metres."))
        .param(ParamDef::int("seed", 0).doc("Changes the course."))
        .cook(|c| {
            let (from, to) = (c.vec3("from"), c.vec3("to"));
            let axis = xz(to - from);
            let span = axis.length();
            if span <= 0.0 {
                return Err("`from` and `to` are the same place on the ground".into());
            }
            let (amplitude, wavelength) = (c.f32("amplitude"), c.f32("wavelength").max(1e-3));
            let (irregular, pin) = (c.f32("irregularity").clamp(0.0, 1.0), c.bool("pin_ends"));
            let seed = c.seed("seed");
            let (phase, slow_phase) = (rand01(seed, 0) * TAU, rand01(seed, 1) * TAU);
            let forward = axis / span;
            // Right of travel on the ground plane.
            let side = Vec2::new(-forward.y, forward.x);
            let count = ((span / c.f32("spacing").max(1e-3)).ceil() as usize).clamp(1, 1_000_000);
            let mut geo = Geometry::new();
            let first = geo.add_points((0..=count).map(|i| {
                let t = i as f32 / count as f32;
                let s = t * span;
                let turns = s / wavelength;
                let regular = sin(turns * TAU + phase);
                let wander = 0.6 * sin(turns * TAU / 2.7 + slow_phase) + 0.8 * perlin2(Vec2::new(turns * 1.7, 0.5), seed);
                let ease = if pin {
                    let margin = (wavelength / span).min(0.5);
                    smoothstep(0.0, margin, t) * smoothstep(0.0, margin, 1.0 - t)
                } else {
                    1.0
                };
                let offset = amplitude * ease * (regular * (1.0 - 0.5 * irregular) + wander * irregular);
                let ground = xz(from) + forward * s + side * offset;
                Vec3::new(ground.x, from.y + (to.y - from.y) * t, ground.y)
            }));
            geo.add_polyline(&(first..first + count as u32 + 1).collect::<Vec<_>>());
            set_width(&mut geo, c.f32("width"))?;
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "curve_offset",
            "curve",
            "Moves each curve sideways on the ground plane. Positive distances go to the right of travel, which grows an outline that faces up.",
        )
        .input("curve", ValueType::Geometry)
        .param(ParamDef::float("distance", 1.0).range(-50.0, 50.0).doc("Metres to the right of travel; negative goes left."))
        .param(ParamDef::float("mitre_limit", 3.0).range(1.0, 10.0).doc("How far a sharp corner may move, as a multiple of `distance`."))
        .cook(|c| {
            let curve = c.geometry("curve")?;
            let (distance, limit) = (c.f32("distance"), c.f32("mitre_limit").max(1.0));
            let out = shapes::shapes(&curve)
                .into_iter()
                .map(|s| (s.prim, s.closed, offset_shape(&s, distance, limit)))
                .collect();
            Ok(rebuild(&curve, out)?.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "curve_catenary",
            "curve",
            "A hanging cable between two positions: a power line, a rope, a chain.",
        )
        .param(ParamDef::vec3("from", [0.0, 5.0, 0.0]).doc("One support, in metres."))
        .param(ParamDef::vec3("to", [20.0, 5.0, 0.0]).doc("The other support."))
        .param(
            ParamDef::float("sag", 1.0).range(0.0, 50.0).doc(
                "How far the cable would hang below level supports this far apart, in metres. 0 is a straight line.",
            ),
        )
        .param(ParamDef::int("points", 17).range(2.0, 256.0).doc("Number of points."))
        .cook(|c| {
            let (from, to, sag, count) = (c.vec3("from"), c.vec3("to"), c.f32("sag"), c.usize("points").max(2));
            let span = xz(to - from).length();
            let drop = catenary(span, to.y - from.y, sag);
            let mut geo = Geometry::new();
            let first = geo.add_points((0..count).map(|i| {
                let t = i as f32 / (count - 1) as f32;
                let mut p = from.lerp(to, t);
                p.y = from.y + drop(t);
                p
            }));
            geo.add_polyline(&(first..first + count as u32).collect::<Vec<_>>());
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "curve_fill",
            "curve",
            "Fills outlines with triangles (ear clipping), so concave polygons render correctly. Polylines are closed first if `close` is on.",
        )
        .input("curve", ValueType::Geometry)
        .param(ParamDef::bool("close", true).doc("Also fill polylines, as if their ends were joined."))
        .param(ParamDef::bool("flatten", false).doc("Put every point of an outline at the outline's mean height."))
        .cook(|c| {
            let curve = c.geometry("curve")?;
            let (close, flatten) = (c.bool("close"), c.bool("flatten"));
            let mut geo = Geometry::new();
            let mut sources = Vec::new();
            for shape in shapes::shapes(&curve) {
                if (!shape.closed && !close) || shape.points.len() < 3 {
                    continue;
                }
                let mean = shapes::centroid(&shape.points).y;
                let first = geo.add_points(shape.points.iter().map(|&p| if flatten { Vec3::new(p.x, mean, p.z) } else { p }));
                for [a, b, d] in ear_clip(&shape.flat()) {
                    geo.add_polygon(&[first + a, first + b, first + d]);
                    sources.push(shape.prim as u32);
                }
            }
            *geo.attribs_mut(AttribClass::Prim) = curve.prims().gather(&sources);
            geo.materials = curve.materials.clone();
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "sweep",
            "curve",
            "Sweeps a circle, or the `profile` curve, along each polyline to make a tube, a ribbon or a moulding. The point attribute `pscale` scales the section. A profile is drawn in its XY plane: an open one drawn left to right faces up, a closed one drawn clockwise faces outwards.",
        )
        .input("curve", ValueType::Geometry)
        .optional_input("profile", ValueType::Geometry)
        .param(
            ParamDef::float("radius", 0.1)
                .range(0.001, 5.0)
                .doc("Tube radius in metres. With a profile, a scale applied to it (1 keeps its size)."),
        )
        .param(
            ParamDef::int("sides", 8)
                .range(3.0, 64.0)
                .doc("Segments around the tube. Ignored with a profile."),
        )
        .param(ParamDef::bool("caps", true).doc("Close both ends with a polygon. Open profiles and closed paths have no caps."))
        .param(ParamDef::bool("outlines", false).doc("Also sweep around the closed outline of each polygon in the path."))
        .param(ParamDef::bool("upright", false).doc(
            "Keep the section upright: its x runs to the right of travel on the ground plane and its y is up. Off carries the section along the curve without twisting.",
        ))
        .cook(sweep),
    );
}

/// Stores a positive width as the primitive attribute `width`.
fn set_width(geo: &mut Geometry, width: f32) -> Result<(), wurld_graph::CookError> {
    if width > 0.0 {
        let widths = vec![width; geo.num_prims()];
        geo.prims_mut().set("width", widths)?;
    }
    Ok(())
}

/// A shape moved sideways on the ground plane, with mitred corners.
fn offset_shape(shape: &Shape, distance: f32, limit: f32) -> Vec<Vec3> {
    let flat = shape.flat();
    let n = flat.len();
    let right = |a: Vec2, b: Vec2| {
        let t = (b - a).normalize_or_zero();
        Vec2::new(-t.y, t.x)
    };
    (0..n)
        .map(|i| {
            let before = if i > 0 {
                Some(i - 1)
            } else {
                shape.closed.then_some(n - 1)
            };
            let after = if i + 1 < n {
                Some(i + 1)
            } else {
                shape.closed.then_some(0)
            };
            let a = before.map(|b| right(flat[b], flat[i]));
            let b = after.map(|b| right(flat[i], flat[b]));
            let push = match (a, b) {
                (Some(a), Some(b)) => {
                    let mid = (a + b).normalize_or(a);
                    // Keep the offset lines at `distance`: lengthen the mitre.
                    mid * (1.0 / mid.dot(a).max(1.0 / limit))
                }
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => Vec2::ZERO,
            };
            let p = shape.points[i];
            Vec3::new(p.x + push.x * distance, p.y, p.z + push.y * distance)
        })
        .collect()
}

/// The height of a hanging cable at the fraction `t` of the way across a
/// horizontal `span`, relative to the first support. `rise` is the height of
/// the second support above the first; `sag` is the dip level supports
/// would give.
fn catenary(span: f32, rise: f32, sag: f32) -> impl Fn(f32) -> f32 {
    let cosh = |x: f32| (exp(x) + exp(-x)) / 2.0;
    let sinh = |x: f32| (exp(x) - exp(-x)) / 2.0;
    // Solve sag = a (cosh(span / 2a) - 1) for a by bisection on u = span / 2a.
    let a = if sag > 1e-5 && span > 1e-5 {
        let target = sag / (span / 2.0);
        let (mut lo, mut hi) = (1e-4f32, 20.0f32);
        for _ in 0..60 {
            let u = (lo + hi) / 2.0;
            if (cosh(u) - 1.0) / u < target { lo = u } else { hi = u }
        }
        span / (lo + hi)
    } else {
        0.0
    };
    move |t: f32| {
        if a <= 0.0 {
            return rise * t;
        }
        // y = a cosh((x - x0) / a) + c through both supports.
        let k = rise / (2.0 * a * sinh(span / (2.0 * a)));
        let x0 = span / 2.0 - a * ln(k + (k * k + 1.0).sqrt());
        a * (cosh((t * span - x0) / a) - cosh(-x0 / a))
    }
}

fn sweep(c: &mut Cook) -> CookResult {
    let curve = c.geometry("curve")?;
    let outlines = c.bool("outlines");
    let profile = c.opt::<std::sync::Arc<Geometry>>("profile")?;
    let (radius, sides, caps, upright) = (
        c.f32("radius"),
        c.usize("sides").max(3),
        c.bool("caps"),
        c.bool("upright"),
    );
    // Each section is a list of (x, y) offsets, closed or open, with a u per point.
    let sections: Vec<(Vec<Vec2>, bool)> = match &profile {
        Some(profile) => shapes::shapes(profile)
            .into_iter()
            .map(|s| {
                (
                    s.points.iter().map(|p| Vec2::new(p.x, p.y) * radius).collect(),
                    s.closed,
                )
            })
            .collect(),
        None => {
            // The circle runs from the frame's normal towards t × normal, as
            // it always has; in section coordinates that is clockwise.
            let ring = (0..sides).map(|j| {
                let a = j as f32 / sides as f32 * TAU;
                Vec2::new(cos(a), -sin(a)) * radius
            });
            vec![(ring.collect(), true)]
        }
    };
    if sections.is_empty() {
        return Err("input `profile` has no curve".into());
    }
    let scales = curve.points().get::<f32>(names::PSCALE);
    let positions = curve.positions();
    let mut geo = Geometry::new();
    let mut uvs: Vec<Vec2> = Vec::new();
    for prim in 0..curve.num_prims() {
        let looped = curve.prim_kind(prim) == PrimKind::Polygon;
        if looped && !outlines {
            continue;
        }
        let mut line = curve.prim_points(prim);
        // Some imported outlines repeat the first point at the end.
        while looped && line.len() > 1 && positions[line[0] as usize] == positions[line[line.len() - 1] as usize] {
            line = &line[..line.len() - 1];
        }
        let n = line.len();
        if n < 2 + usize::from(looped) {
            continue;
        }
        // The closing span ends on ring zero but has its own end V on the corners.
        let mut lengths = vec![0.0; n + usize::from(looped)];
        for k in 1..lengths.len() {
            lengths[k] = lengths[k - 1] + positions[line[k - 1] as usize].distance(positions[line[k % n] as usize]);
        }
        let frames = sweep_frames(line, positions, upright, looped, &lengths);
        for (section, closed) in &sections {
            let m = section.len();
            let girth: f32 = match profile {
                Some(_) => {
                    shapes::length(&section.iter().map(|p| p.extend(0.0)).collect::<Vec<_>>(), *closed).max(1e-6)
                }
                None => TAU * radius,
            };
            let first = geo.num_points() as u32;
            for (&point, (side, up)) in line.iter().zip(&frames) {
                let centre = positions[point as usize];
                let scale = scales.map_or(1.0, |s| s[point as usize]);
                geo.add_points(section.iter().map(|o| centre + (*side * o.x + *up * o.y) * scale));
            }
            let ring = |k: usize, j: usize| first + (k * m + j % m) as u32;
            let spans = if *closed { m } else { m - 1 };
            for (k, span) in lengths.windows(2).enumerate() {
                // One unit of v is one turn of u, so textures keep their shape.
                let (v0, v1) = (span[0] / girth, span[1] / girth);
                let next = (k + 1) % n;
                for j in 0..spans {
                    geo.add_polygon(&[ring(k, j), ring(k, j + 1), ring(next, j + 1), ring(next, j)]);
                    let (u0, u1) = (j as f32 / spans as f32, (j + 1) as f32 / spans as f32);
                    uvs.extend([
                        Vec2::new(u0, v0),
                        Vec2::new(u1, v0),
                        Vec2::new(u1, v1),
                        Vec2::new(u0, v1),
                    ]);
                }
            }
            if caps && *closed && !looped {
                let last = first + ((line.len() - 1) * m) as u32;
                geo.add_polygon(&(first..first + m as u32).rev().collect::<Vec<_>>());
                geo.add_polygon(&(last..last + m as u32).collect::<Vec<_>>());
                uvs.extend(std::iter::repeat_n(Vec2::ZERO, 2 * m));
            }
        }
    }
    geo.attribs_mut(AttribClass::Vertex).set(names::UV, uvs)?;
    Ok(geo.into())
}

/// A (side, up) pair at each point, with up = side × tangent.
fn sweep_frames(line: &[u32], positions: &[Vec3], upright: bool, looped: bool, lengths: &[f32]) -> Vec<(Vec3, Vec3)> {
    let at = |i: usize| positions[line[i] as usize];
    let n = line.len();
    let tangent = |i: usize| {
        let before = if looped && i == 0 { n - 1 } else { i.saturating_sub(1) };
        let after = if looped && i + 1 == n { 0 } else { (i + 1).min(n - 1) };
        (at(after) - at(before)).normalize_or(if upright { Vec3::NEG_Z } else { Vec3::Y })
    };
    if upright {
        // Side is to the right of travel on the ground plane.
        let mut side = Vec3::X;
        return (0..n)
            .map(|i| {
                let t = tangent(i);
                side = t.cross(Vec3::Y).normalize_or(side);
                (side, side.cross(t).normalize_or(Vec3::Y))
            })
            .collect();
    }

    // Parallel transport carries the section through each bend.
    let mut tangent_before = tangent(0);
    let mut normal = tangent_before.any_orthonormal_vector();
    let mut frames: Vec<_> = (0..n)
        .map(|i| {
            let t = tangent(i);
            // Rotate the normal by the turn of the tangent, then square it up.
            let turn = wurld_core::Quat::from_rotation_arc(tangent_before, t);
            normal = (turn * normal)
                .reject_from_normalized(t)
                .normalize_or(t.any_orthonormal_vector());
            tangent_before = t;
            (normal, normal.cross(t))
        })
        .collect();
    if looped && lengths[n] > 0.0 {
        // A non-planar loop can return with a rotated frame. Spread the
        // opposite roll by arc length, including the last span across the seam.
        let end = wurld_core::Quat::from_rotation_arc(tangent_before, tangent(0)) * normal;
        let roll = atan2(end.dot(frames[0].1), end.dot(frames[0].0));
        for ((side, up), &distance) in frames.iter_mut().zip(lengths) {
            let angle = roll * (distance / lengths[n]);
            let (s, c) = (sin(angle), cos(angle));
            (*side, *up) = (*side * c - *up * s, *up * c + *side * s);
        }
    }
    frames
}

#[cfg(test)]
mod tests {
    use crate::testing::cook_geometry;
    use wurld_core::{AttribClass, PrimKind, Vec2, Vec3};

    #[test]
    fn line_is_one_polyline() {
        let geo = cook_geometry(r#"{ "out": { "type": "line", "params": { "to": [0, 4, 0], "points": 5 } } }"#);
        assert_eq!(
            (geo.num_points(), geo.num_prims(), geo.prim_kind(0)),
            (5, 1, PrimKind::Polyline)
        );
        assert_eq!(geo.positions()[3], Vec3::new(0.0, 3.0, 0.0));
    }

    #[test]
    fn sweep_makes_a_closed_outward_tube() {
        let geo = cook_geometry(
            r#"{ "line": { "type": "line", "params": { "to": [0, 4, 0], "points": 5 } },
                 "out": { "type": "sweep", "inputs": { "curve": "line" }, "params": { "radius": 0.5, "sides": 6 } } }"#,
        );
        assert_eq!((geo.num_points(), geo.num_prims()), (30, 4 * 6 + 2));
        for (i, p) in geo.positions().iter().enumerate() {
            assert!(
                (Vec2::new(p.x, p.z).length() - 0.5).abs() < 1e-5,
                "point {i} is off the tube: {p}"
            );
        }
        // Sides face away from the axis, caps face along it.
        for prim in 0..24 {
            let n = geo.prim_area_normal(prim);
            let p = geo.positions()[geo.prim_points(prim)[0] as usize];
            assert!(
                n.dot(Vec3::new(p.x, 0.0, p.z)) > 0.0 && n.y.abs() < 1e-5,
                "prim {prim}: {n}"
            );
        }
        assert!(geo.prim_area_normal(24).y < 0.0 && geo.prim_area_normal(25).y > 0.0);
        let uvs = geo.attribs(AttribClass::Vertex).get::<Vec2>("uv").unwrap();
        assert_eq!(uvs.len(), geo.num_vertices());
        assert_eq!(uvs[1], Vec2::new(1.0 / 6.0, 0.0));
    }

    #[test]
    fn sweep_follows_bends_and_pscale() {
        let geo = cook_geometry(
            r#"{ "line": { "type": "line", "params": { "to": [3, 0, 0], "points": 4 } },
                 "bent": { "type": "wrangle", "inputs": { "in": "line" }, "params": { "code": "@P.y = @P.x * @P.x * 0.3; @pscale = 1 - @P.x / 6;" } },
                 "out": { "type": "sweep", "inputs": { "curve": "bent" }, "params": { "radius": 0.2, "sides": 8, "caps": false } } }"#,
        );
        assert_eq!(geo.num_prims(), 24);
        let radius_at = |ring: usize, centre: Vec3| geo.positions()[ring * 8].distance(centre);
        assert!((radius_at(0, Vec3::ZERO) - 0.2).abs() < 1e-5);
        assert!((radius_at(3, Vec3::new(3.0, 2.7, 0.0)) - 0.1).abs() < 1e-5);
    }

    #[test]
    fn sweep_outlines_are_opt_in_and_share_the_seam_ring() {
        let sweep = |params: &str| {
            cook_geometry(&format!(
                r#"{{ "rail": {{ "type": "curve", "params": {{ "closed": true, "points": "0 0, 0 3, 4 3, 4 0, 0 0" }} }},
                      "out": {{ "type": "sweep", "inputs": {{ "curve": "rail" }}, "params": {{ {params} }} }} }}"#
            ))
        };
        assert_eq!(sweep("").num_points(), 0);
        let geo = sweep(r#""outlines": true, "radius": 0.5, "sides": 6"#);
        // Four rings of six, with no duplicate closing ring or end caps.
        assert_eq!((geo.num_points(), geo.num_prims()), (24, 24));
        assert_eq!(geo.prim_points(18), &[18, 19, 1, 0]);
        assert_eq!(geo.prim_points(23), &[23, 18, 0, 5]);
        let uv = geo.attribs(AttribClass::Vertex).get::<Vec2>("uv").unwrap();
        assert_eq!(uv[0], Vec2::ZERO);
        assert_eq!(uv[18 * 4], uv[12 * 4 + 3]);
        assert!((uv[18 * 4 + 3].y - 14.0 / std::f32::consts::PI).abs() < 1e-5);
        assert_eq!(uv[23 * 4 + 2].x, 1.0);
    }

    #[test]
    fn upright_outline_uses_both_neighbours_at_the_seam() {
        let geo = cook_geometry(
            r#"{ "rail": { "type": "curve", "params": { "closed": true, "points": "0 0, 0 2, 2 2, 2 0" } },
                 "ribbon": { "type": "curve", "params": { "components": "xyz", "points": "-1 0 0, 1 0 0" } },
                 "out": { "type": "sweep", "inputs": { "curve": "rail", "profile": "ribbon" },
                          "params": { "outlines": true, "upright": true } } }"#,
        );
        assert_eq!((geo.num_points(), geo.num_prims()), (8, 4));
        assert!((0..4).all(|p| geo.prim_area_normal(p).y > 0.0));
        let side = (geo.positions()[1] - geo.positions()[0]).normalize();
        assert!(side.dot(Vec3::new(-1.0, 0.0, -1.0).normalize()) > 0.99999);
    }

    #[test]
    fn non_planar_outline_spreads_frame_roll_over_the_whole_loop() {
        let points = [
            Vec3::ZERO,
            Vec3::new(0.0, 4.0, 3.0),
            Vec3::new(2.0, 1.0, 5.0),
            Vec3::new(4.0, -4.0, 2.0),
            Vec3::new(3.0, 2.0, 0.0),
        ];
        let mut lengths = [0.0; 6];
        for i in 0..5 {
            lengths[i + 1] = lengths[i] + points[i].distance(points[(i + 1) % 5]);
        }
        let frames = super::sweep_frames(&[0, 1, 2, 3, 4], &points, false, true, &lengths);
        let tangent = |i: usize| (points[(i + 1) % 5] - points[(i + 4) % 5]).normalize();
        let roll_per_metre = |i: usize| {
            let next = (i + 1) % 5;
            let side = wurld_core::Quat::from_rotation_arc(tangent(i), tangent(next)) * frames[i].0;
            let roll = super::atan2(side.dot(frames[next].1), side.dot(frames[next].0));
            roll / (lengths[i + 1] - lengths[i])
        };
        let rate = roll_per_metre(0);
        assert!(rate.abs() > 1e-3);
        for i in 1..5 {
            assert!((roll_per_metre(i) - rate).abs() < 1e-5);
        }
    }
}

#[cfg(test)]
mod more_tests {
    use crate::testing::{cook_error, cook_geometry};
    use wurld_core::{PrimKind, Vec3};

    #[test]
    fn curve_literals_make_polylines_and_upward_polygons() {
        let geo = cook_geometry(
            r#"{ "out": { "type": "curve", "params": { "points": "0 0, 4 0, 4 3; [[10, 10], [12, 10]]", "y": 2, "width": 3 } } }"#,
        );
        assert_eq!((geo.num_prims(), geo.num_points()), (2, 5));
        assert_eq!(geo.prim_kind(0), PrimKind::Polyline);
        assert_eq!(geo.positions()[2], Vec3::new(4.0, 2.0, 3.0));
        assert_eq!(geo.prims().get::<f32>("width").unwrap(), [3.0, 3.0]);
        // Either winding is stored facing up.
        for points in ["0 0, 4 0, 4 3", "4 3, 4 0, 0 0"] {
            let geo = cook_geometry(&format!(
                r#"{{ "out": {{ "type": "curve", "params": {{ "points": "{points}", "closed": true }} }} }}"#
            ));
            assert_eq!(geo.prim_kind(0), PrimKind::Polygon);
            assert!(geo.prim_area_normal(0).y > 0.0);
        }
        let xyz = cook_geometry(
            r#"{ "out": { "type": "curve", "params": { "points": "1 2 3, 4 5 6", "components": "xyz" } } }"#,
        );
        assert_eq!(xyz.positions()[1], Vec3::new(4.0, 5.0, 6.0));
        assert!(
            cook_error(r#"{ "out": { "type": "curve", "params": { "points": "1 2 3" } } }"#).contains("multiple of 2")
        );
    }

    #[test]
    fn chaikin_and_resample_keep_ends_and_prim_attributes() {
        let nodes = |node: &str| {
            format!(
                r#"{{ "path": {{ "type": "curve", "params": {{ "points": "0 0, 10 0, 10 10", "width": 2 }} }},
                     "out": {{ {node}, "inputs": {{ "curve": "path" }} }} }}"#
            )
        };
        let smooth = cook_geometry(&nodes(r#""type": "curve_chaikin", "params": { "iterations": 3 }"#));
        assert_eq!(smooth.num_points(), 10);
        assert_eq!(smooth.positions()[0], Vec3::ZERO);
        assert_eq!(*smooth.positions().last().unwrap(), Vec3::new(10.0, 0.0, 10.0));
        assert_eq!(smooth.prims().get::<f32>("width").unwrap(), [2.0]);
        let even = cook_geometry(&nodes(r#""type": "curve_resample", "params": { "spacing": 2 }"#));
        assert_eq!(even.num_points(), 11);
        assert!((even.positions()[1].x - 2.0).abs() < 1e-4);
        let counted = cook_geometry(&nodes(r#""type": "curve_resample", "params": { "count": 4 }"#));
        assert_eq!(counted.num_points(), 5);
        assert_eq!(counted.positions()[2], Vec3::new(10.0, 0.0, 0.0));
    }

    #[test]
    fn meander_wanders_between_its_ends() {
        let nodes = |seed: u32| {
            format!(
                r#"{{ "out": {{ "type": "curve_meander", "params": {{ "from": [0, 30, -400], "to": [0, 10, 400],
                    "amplitude": 50, "wavelength": 200, "spacing": 5, "seed": {seed}, "width": 8 }} }} }}"#
            )
        };
        let river = cook_geometry(&nodes(1));
        let p = river.positions();
        assert_eq!(p.len(), 161);
        assert!((p[0] - Vec3::new(0.0, 30.0, -400.0)).length() < 1e-3);
        assert!((p[160] - Vec3::new(0.0, 10.0, 400.0)).length() < 1e-3);
        let reach = p.iter().map(|q| q.x.abs()).fold(0.0, f32::max);
        assert!(reach > 20.0 && reach < 110.0, "swings {reach} m");
        assert!(
            p.windows(2).all(|w| w[1].y <= w[0].y && w[1].z > w[0].z),
            "falls downstream"
        );
        assert_eq!(*river, *cook_geometry(&nodes(1)));
        assert_ne!(river.positions(), cook_geometry(&nodes(2)).positions());
    }

    #[test]
    fn offset_moves_right_of_travel_and_grows_outlines() {
        let line = cook_geometry(
            r#"{ "path": { "type": "curve", "params": { "points": "0 0, 0 -10" } },
                 "out": { "type": "curve_offset", "inputs": { "curve": "path" }, "params": { "distance": 2 } } }"#,
        );
        // Heading north, the right is east.
        assert!(line.positions().iter().all(|p| (p.x - 2.0).abs() < 1e-5));
        let square = cook_geometry(
            r#"{ "path": { "type": "curve", "params": { "points": "0 0, 10 0, 10 10, 0 10", "closed": true } },
                 "out": { "type": "curve_offset", "inputs": { "curve": "path" }, "params": { "distance": 1 } } }"#,
        );
        let size = square.bounds().size();
        assert!((size.x - 12.0).abs() < 1e-4 && (size.z - 12.0).abs() < 1e-4, "{size}");
    }

    #[test]
    fn catenary_hangs_by_its_sag() {
        let cable = cook_geometry(
            r#"{ "out": { "type": "curve_catenary", "params": { "from": [0, 8, 0], "to": [30, 8, 0], "sag": 2, "points": 31 } } }"#,
        );
        let p = cable.positions();
        assert!((p[0].y - 8.0).abs() < 1e-4 && (p[30].y - 8.0).abs() < 1e-3);
        assert!((p[15].y - 6.0).abs() < 0.02, "lowest point {}", p[15].y);
        assert!(p[5].y > p[10].y && p[10].y > p[15].y);
        let sloped = cook_geometry(
            r#"{ "out": { "type": "curve_catenary", "params": { "from": [0, 8, 0], "to": [30, 14, 0], "sag": 2, "points": 31 } } }"#,
        );
        let q = sloped.positions();
        assert!((q[30].y - 14.0).abs() < 1e-2, "{}", q[30].y);
        assert!(q[15].y < 11.0 - 1.5, "it hangs below the chord");
        let straight = cook_geometry(
            r#"{ "out": { "type": "curve_catenary", "params": { "from": [0, 0, 0], "to": [10, 5, 0], "sag": 0, "points": 3 } } }"#,
        );
        assert_eq!(straight.positions()[1], Vec3::new(5.0, 2.5, 0.0));
    }

    #[test]
    fn fill_triangulates_concave_outlines() {
        let geo = cook_geometry(
            r#"{ "l": { "type": "curve", "params": { "points": "0 0, 4 0, 4 1, 1 1, 1 4, 0 4", "closed": true, "y": 3 } },
                 "out": { "type": "curve_fill", "inputs": { "curve": "l" } } }"#,
        );
        assert_eq!((geo.num_points(), geo.num_prims()), (6, 4));
        let mut area = 0.0;
        for prim in 0..4 {
            let n = geo.prim_area_normal(prim);
            assert!(n.y > 0.0 && n.x == 0.0 && n.z == 0.0);
            area += n.y / 2.0;
        }
        assert!((area - 7.0).abs() < 1e-4);
    }

    #[test]
    fn sweep_with_a_profile_makes_an_upright_ribbon() {
        let geo = cook_geometry(
            r#"{ "path": { "type": "curve", "params": { "points": "0 0, 0 -10, 10 -20", "y": 1 } },
                 "section": { "type": "curve", "params": { "points": "-1.5 0 0, 1.5 0 0", "components": "xyz" } },
                 "out": { "type": "sweep", "inputs": { "curve": "path", "profile": "section" }, "params": { "radius": 1, "upright": true } } }"#,
        );
        assert_eq!((geo.num_points(), geo.num_prims()), (6, 2));
        assert!(
            geo.positions().iter().all(|p| (p.y - 1.0).abs() < 1e-5),
            "the ribbon is flat"
        );
        assert!((0..2).all(|prim| geo.prim_area_normal(prim).y > 0.0), "and faces up");
        // 3 m wide where the path runs north.
        assert!((geo.positions()[0].x + 1.5).abs() < 1e-4 && (geo.positions()[1].x - 1.5).abs() < 1e-4);
    }
}
