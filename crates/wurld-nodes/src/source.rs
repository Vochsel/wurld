//! Primitive shapes to start a graph from.

use std::collections::HashMap;
use wurld_core::{AttribClass, Geometry, Vec2, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry};

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "box",
            "source",
            "An axis-aligned box of quads. Faces share points, so it deforms without opening.",
        )
        .param(ParamDef::vec3("size", [1.0; 3]).doc("Edge lengths in metres."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle of the box."))
        .param(
            ParamDef::int("divisions", 1)
                .range(1.0, 32.0)
                .doc("Quads along each edge."),
        )
        .cook(|c| Ok(make_box(c.vec3("size"), c.vec3("centre"), c.usize("divisions").max(1)).into())),
    );
    registry.add(
        NodeDef::new(
            "grid",
            "source",
            "A flat grid of quads in the ground plane, facing up, with `uv` from 0 to 1.",
        )
        .param(ParamDef::vec3("size", [10.0, 0.0, 10.0]).doc("Extent in metres along X and Z. Y is ignored."))
        .param(ParamDef::vec3("centre", [0.0; 3]).doc("Position of the middle of the grid."))
        .param(ParamDef::int("columns", 10).range(1.0, 512.0).doc("Quads along X."))
        .param(ParamDef::int("rows", 10).range(1.0, 512.0).doc("Quads along Z."))
        .cook(|c| {
            let (size, centre) = (c.vec3("size"), c.vec3("centre"));
            let (columns, rows) = (c.usize("columns").max(1), c.usize("rows").max(1));
            let mut geo = Geometry::new();
            let mut uvs = Vec::new();
            for j in 0..=rows {
                for i in 0..=columns {
                    let uv = Vec2::new(i as f32 / columns as f32, j as f32 / rows as f32);
                    geo.add_point(centre + Vec3::new((uv.x - 0.5) * size.x, 0.0, (uv.y - 0.5) * size.z));
                    uvs.push(uv);
                }
            }
            geo.points_mut().set(names::UV, uvs)?;
            let at = |i: usize, j: usize| (j * (columns + 1) + i) as u32;
            for j in 0..rows {
                for i in 0..columns {
                    geo.add_polygon(&[at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]);
                }
            }
            Ok(geo.into())
        }),
    );
}

fn make_box(size: Vec3, centre: Vec3, n: usize) -> Geometry {
    let mut geo = Geometry::new();
    let mut lattice: HashMap<[usize; 3], u32> = HashMap::new();
    let mut point = |geo: &mut Geometry, at: [usize; 3]| {
        *lattice.entry(at).or_insert_with(|| {
            let unit = Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32) / n as f32 - 0.5;
            geo.add_point(centre + unit * size)
        })
    };
    // Each face: the fixed axis, its side, and the two axes that span it,
    // ordered so the quads face outward.
    for (axis, u_axis, v_axis) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
        for side in [0, n] {
            for j in 0..n {
                for i in 0..n {
                    let corner = |du: usize, dv: usize| {
                        let mut at = [0; 3];
                        at[axis] = side;
                        at[u_axis] = i + du;
                        at[v_axis] = j + dv;
                        at
                    };
                    let mut quad =
                        [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)].map(|at| point(&mut geo, at));
                    if side == 0 {
                        quad.reverse();
                    }
                    geo.add_polygon(&quad);
                }
            }
        }
    }
    debug_assert_eq!(geo.attribs(AttribClass::Prim).len(), 6 * n * n);
    geo
}

#[cfg(test)]
mod tests {
    use crate::testing::cook_geometry;
    use wurld_core::{Vec2, Vec3};

    #[test]
    fn box_faces_point_outward() {
        let geo = cook_geometry(
            r#"{ "out": { "type": "box", "params": { "size": [2, 4, 6], "centre": [1, 0, 0], "divisions": 3 } } }"#,
        );
        assert_eq!((geo.num_points(), geo.num_prims()), (56, 54));
        assert_eq!(geo.bounds().min, Vec3::new(0.0, -2.0, -3.0));
        assert_eq!(geo.bounds().max, Vec3::new(2.0, 2.0, 3.0));
        let centre = Vec3::X;
        for prim in 0..geo.num_prims() {
            let on_face = geo.positions()[geo.prim_points(prim)[0] as usize];
            assert!(
                geo.prim_area_normal(prim).dot(on_face - centre) > 0.0,
                "prim {prim} faces inward"
            );
        }
    }

    #[test]
    fn grid_faces_up() {
        let geo =
            cook_geometry(r#"{ "out": { "type": "grid", "params": { "size": [4, 0, 2], "columns": 4, "rows": 2 } } }"#);
        assert_eq!((geo.num_points(), geo.num_prims()), (15, 8));
        assert!((0..8).all(|prim| geo.prim_area_normal(prim).y > 0.0));
        assert_eq!(geo.positions()[14], Vec3::new(2.0, 0.0, 1.0));
        assert_eq!(geo.points().get::<Vec2>("uv").unwrap()[14], Vec2::ONE);
    }
}
