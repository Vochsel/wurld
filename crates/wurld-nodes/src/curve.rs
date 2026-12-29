//! Curves: polylines, and surfaces built along them.

use std::f32::consts::TAU;
use wurld_core::math::{cos, sin};
use wurld_core::{AttribClass, Geometry, PrimKind, Vec2, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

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
            "sweep",
            "curve",
            "Sweeps a circle along each polyline to make a tube. The point attribute `pscale` scales the radius.",
        )
        .input("curve", ValueType::Geometry)
        .param(
            ParamDef::float("radius", 0.1)
                .range(0.001, 5.0)
                .doc("Tube radius in metres."),
        )
        .param(
            ParamDef::int("sides", 8)
                .range(3.0, 64.0)
                .doc("Segments around the tube."),
        )
        .param(ParamDef::bool("caps", true).doc("Close both ends with a polygon."))
        .cook(|c| {
            let curve = c.geometry("curve")?;
            let (radius, sides, caps) = (c.f32("radius"), c.usize("sides").max(3), c.bool("caps"));
            let scales = curve.points().get::<f32>(names::PSCALE);
            let positions = curve.positions();
            let mut geo = Geometry::new();
            let mut uvs: Vec<Vec2> = Vec::new();
            for prim in (0..curve.num_prims()).filter(|&p| curve.prim_kind(p) == PrimKind::Polyline) {
                let line = curve.prim_points(prim);
                let rings = sweep_rings(line, positions);
                let first = geo.num_points() as u32;
                let mut distance = 0.0;
                for (k, (&point, (normal, binormal))) in line.iter().zip(&rings).enumerate() {
                    let centre = positions[point as usize];
                    let before = distance;
                    if k > 0 {
                        distance += centre.distance(positions[line[k - 1] as usize]);
                    }
                    let r = radius * scales.map_or(1.0, |s| s[point as usize]);
                    geo.add_points((0..sides).map(|j| {
                        let a = j as f32 / sides as f32 * TAU;
                        centre + (*normal * cos(a) + *binormal * sin(a)) * r
                    }));
                    if k == 0 {
                        continue;
                    }
                    // One unit of v is one turn of u, so textures keep their shape.
                    let (v0, v1) = (before / (TAU * radius), distance / (TAU * radius));
                    let ring = |k: usize, j: usize| first + (k * sides + j % sides) as u32;
                    for j in 0..sides {
                        geo.add_polygon(&[ring(k - 1, j), ring(k - 1, j + 1), ring(k, j + 1), ring(k, j)]);
                        let (u0, u1) = (j as f32 / sides as f32, (j + 1) as f32 / sides as f32);
                        uvs.extend([
                            Vec2::new(u0, v0),
                            Vec2::new(u1, v0),
                            Vec2::new(u1, v1),
                            Vec2::new(u0, v1),
                        ]);
                    }
                }
                if caps {
                    let last = first + ((line.len() - 1) * sides) as u32;
                    geo.add_polygon(&(first..first + sides as u32).rev().collect::<Vec<_>>());
                    geo.add_polygon(&(last..last + sides as u32).collect::<Vec<_>>());
                    uvs.extend(std::iter::repeat_n(Vec2::ZERO, 2 * sides));
                }
            }
            geo.attribs_mut(AttribClass::Vertex).set(names::UV, uvs)?;
            Ok(geo.into())
        }),
    );
}

/// A (normal, binormal) pair at each point of a polyline. The frame is
/// carried along the curve without twisting (parallel transport).
fn sweep_rings(line: &[u32], positions: &[Vec3]) -> Vec<(Vec3, Vec3)> {
    let at = |i: usize| positions[line[i] as usize];
    let tangent = |i: usize| (at((i + 1).min(line.len() - 1)) - at(i.saturating_sub(1))).normalize_or(Vec3::Y);
    let mut tangent_before = tangent(0);
    let mut normal = tangent_before.any_orthonormal_vector();
    (0..line.len())
        .map(|i| {
            let t = tangent(i);
            // Rotate the normal by the turn of the tangent, then square it up.
            let turn = wurld_core::Quat::from_rotation_arc(tangent_before, t);
            normal = (turn * normal)
                .reject_from_normalized(t)
                .normalize_or(t.any_orthonormal_vector());
            tangent_before = t;
            (normal, t.cross(normal))
        })
        .collect()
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
}
