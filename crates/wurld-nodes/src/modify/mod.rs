//! Nodes that change geometry they are given.

mod boolean;
mod deform;
mod mesh_ops;

use std::sync::Arc;
use wurld_core::{Geometry, Mat4, NoiseKind, NoiseSpec, Vec3, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

pub fn register(registry: &mut Registry) {
    deform::register(registry);
    mesh_ops::register(registry);
    boolean::register(registry);
    registry.add(
        NodeDef::new(
            "transform",
            "modify",
            "Scales, then rotates, then moves geometry. Normals and instances follow.",
        )
        .input("in", ValueType::Geometry)
        .param(ParamDef::vec3("translate", [0.0; 3]).doc("Move, in metres."))
        .param(ParamDef::vec3("rotate", [0.0; 3]).doc("Degrees about X, Y and Z, applied in that order."))
        .param(ParamDef::vec3("scale", [1.0; 3]).doc("Scale along each axis."))
        .param(
            ParamDef::float("uniform_scale", 1.0)
                .range(0.0, 10.0)
                .doc("Scale along every axis, on top of `scale`."),
        )
        .cook(|c| {
            let rotate = c.vec3("rotate") * std::f32::consts::PI / 180.0;
            let rotation =
                Mat4::from_rotation_z(rotate.z) * Mat4::from_rotation_y(rotate.y) * Mat4::from_rotation_x(rotate.x);
            let matrix = Mat4::from_translation(c.vec3("translate"))
                * rotation
                * Mat4::from_scale(c.vec3("scale") * c.f32("uniform_scale"));
            let mut geo = (*c.geometry("in")?).clone();
            geo.transform(&matrix);
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "merge",
            "modify",
            "Joins geometries into one: points, primitives, instances and materials.",
        )
        .multi_input("in", ValueType::Geometry)
        .cook(|c| {
            let mut out = Geometry::new();
            for geo in c.all::<Arc<Geometry>>("in")? {
                out.merge(&geo)?;
            }
            Ok(out.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "noise_displace",
            "modify",
            "Moves points along their normals, or straight up, by seeded noise.",
        )
        .input("in", ValueType::Geometry)
        .param(
            ParamDef::float("amplitude", 0.2)
                .range(0.0, 10.0)
                .doc("Largest displacement in metres, either way."),
        )
        .param(
            ParamDef::float("frequency", 1.0)
                .range(0.01, 10.0)
                .doc("Noise cells per metre."),
        )
        .param(
            ParamDef::int("octaves", 3)
                .range(1.0, 8.0)
                .doc("Layers of detail, each twice as fine and half as strong."),
        )
        .param(ParamDef::choice("kind", &NoiseKind::NAMES).doc("The noise function."))
        .param(ParamDef::bool("ridged", false).doc("Fold the noise into sharp ridges."))
        .param(ParamDef::choice("direction", &["normal", "up"]).doc("Displace along the point normal, or along +Y."))
        .param(ParamDef::vec3("offset", [0.0; 3]).doc("Moves the noise pattern through the geometry, in metres."))
        .param(ParamDef::int("seed", 0).doc("Changes the pattern."))
        .cook(|c| {
            let noise = NoiseSpec {
                kind: NoiseKind::from_name(c.str("kind")).expect("the schema lists only known kinds"),
                seed: c.seed("seed"),
                frequency: c.f32("frequency"),
                octaves: c.usize("octaves") as u32,
                ridged: c.bool("ridged"),
                ..Default::default()
            };
            let (amplitude, offset, along_normal) =
                (c.f32("amplitude"), c.vec3("offset"), c.str("direction") == "normal");
            let mut geo = (*c.geometry("in")?).clone();
            let had_normals = geo.points().has(names::N);
            if along_normal && !had_normals {
                geo.compute_normals();
            }
            let normals = geo.points().get::<Vec3>(names::N).map(<[Vec3]>::to_vec);
            for (i, p) in geo.positions_mut().iter_mut().enumerate() {
                let direction = match (&normals, along_normal) {
                    (Some(normals), true) => normals[i],
                    _ => Vec3::Y,
                };
                *p += direction * amplitude * noise.sample_signed(*p + offset);
            }
            // The surface moved: refresh normals that came in, drop ones made here.
            if had_normals {
                geo.compute_normals();
            } else {
                geo.points_mut().remove(names::N);
            }
            Ok(geo.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::cook_geometry;
    use wurld_core::{Aabb, Vec3};

    #[test]
    fn transform_scales_rotates_then_moves() {
        let geo = cook_geometry(
            r#"{ "box": { "type": "box", "params": { "size": [2, 1, 1] } },
                 "out": { "type": "transform", "inputs": { "in": "box" },
                          "params": { "rotate": [0, 90, 0], "translate": [10, 0, 0], "uniform_scale": 2 } } }"#,
        );
        let bounds = geo.bounds();
        // The long axis now runs along Z.
        assert!((bounds.min - Vec3::new(9.0, -1.0, -2.0)).length() < 1e-4, "{bounds:?}");
        assert!((bounds.max - Vec3::new(11.0, 1.0, 2.0)).length() < 1e-4, "{bounds:?}");
    }

    #[test]
    fn merge_joins_everything() {
        let geo = cook_geometry(
            r#"{ "a": { "type": "box" }, "b": { "type": "grid", "params": { "columns": 2, "rows": 2 } },
                 "out": { "type": "merge", "inputs": { "in": ["a", "b", "a"] } } }"#,
        );
        assert_eq!((geo.num_points(), geo.num_prims()), (8 + 9 + 8, 6 + 4 + 6));
        assert_eq!(geo.prim_points(6)[0], 8, "the grid's indices are offset past the box");
    }

    #[test]
    fn noise_displace_is_seeded_and_bounded() {
        let graph = |seed: u32, direction: &str| {
            format!(
                r#"{{ "grid": {{ "type": "grid", "params": {{ "columns": 20, "rows": 20 }} }},
                      "out": {{ "type": "noise_displace", "inputs": {{ "in": "grid" }},
                               "params": {{ "amplitude": 0.5, "frequency": 0.7, "seed": {seed}, "direction": "{direction}" }} }} }}"#
            )
        };
        let a = cook_geometry(&graph(1, "normal"));
        assert_eq!(a.positions(), cook_geometry(&graph(1, "normal")).positions());
        assert_ne!(a.positions(), cook_geometry(&graph(2, "normal")).positions());
        assert_eq!(
            a.positions(),
            cook_geometry(&graph(1, "up")).positions(),
            "a flat grid's normals are up"
        );
        let Aabb { min, max } = a.bounds();
        assert!(min.y >= -0.5 && max.y <= 0.5 && max.y - min.y > 0.2, "{min} {max}");
        assert_eq!((min.x, max.x), (-5.0, 5.0));
        assert!(!a.points().has("N"));
    }
}
