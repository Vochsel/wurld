//! Scattering points and copying geometry onto them.
//!
//! Scattered points carry a stable `id`. Everything random about a point is
//! keyed on it, so thinning, excluding or adding points elsewhere does not
//! reshuffle the ones that stay.

mod place;

use std::sync::Arc;
use wurld_core::hash::{hash_coords, rand01, unit_f32};
use wurld_core::{Geometry, Mat4, PrimKind, Quat, Vec3, Vec4, names};
use wurld_graph::{NodeDef, ParamDef, Registry, ValueType};

pub fn register(registry: &mut Registry) {
    place::register(registry);
    registry.add(
        NodeDef::new(
            "points",
            "scatter",
            "Bare points written out as a table, one row per point: where hand-placed things stand. `columns` names what each number is. `x`, `y` and `z` are the position; `yaw` is a compass bearing in degrees the copy faces (its +Z turned from south: 0 faces north), stored as `orient`; `variant` and `id` are whole numbers; any other name becomes a number attribute, such as `pscale` or `height`.",
        )
        .param(ParamDef::string("points", "0 0").doc("The rows: numbers separated by spaces, rows by commas or new lines."))
        .param(ParamDef::string("columns", "x z").doc("The name of each column, separated by spaces: `x z`, `x y z`, `x z yaw pscale variant`."))
        .cook(|c| {
            let columns: Vec<&str> = c.str("columns").split_whitespace().collect();
            if columns.is_empty() {
                return Err("`columns` names no column".into());
            }
            let mut rows: Vec<Vec<f32>> = Vec::new();
            for row in c.str("points").split([',', ';', '\n']).map(str::trim).filter(|r| !r.is_empty()) {
                let numbers = row
                    .split_whitespace()
                    .map(|n| n.parse::<f32>().map_err(|_| format!("`{n}` is not a number")))
                    .collect::<Result<Vec<f32>, String>>()?;
                if numbers.len() != columns.len() {
                    return Err(format!("the row `{row}` has {} numbers for {} columns", numbers.len(), columns.len()).into());
                }
                rows.push(numbers);
            }
            let column = |name: &str| columns.iter().position(|&n| n == name);
            let read = |row: &[f32], name: &str| column(name).map_or(0.0, |k| row[k]);
            let mut geo = Geometry::new();
            geo.add_points(rows.iter().map(|r| Vec3::new(read(r, "x"), read(r, "y"), read(r, "z"))));
            for (k, &name) in columns.iter().enumerate() {
                match name {
                    "x" | "y" | "z" => {}
                    "yaw" => {
                        // A copy's front is +Z (south); bearing 0 turns it to north.
                        let orient = rows
                            .iter()
                            .map(|r| {
                                let q = Quat::from_rotation_y((180.0 - r[k]).to_radians());
                                Vec4::new(q.x, q.y, q.z, q.w)
                            })
                            .collect::<Vec<_>>();
                        geo.points_mut().set(names::ORIENT, orient)?;
                    }
                    "variant" | "id" => {
                        geo.points_mut().set(name, rows.iter().map(|r| r[k].round() as i32).collect::<Vec<i32>>())?;
                    }
                    _ => {
                        geo.points_mut().set(name, rows.iter().map(|r| r[k]).collect::<Vec<f32>>())?;
                    }
                }
            }
            if column("id").is_none() {
                geo.points_mut().set(names::ID, (0..rows.len() as i32).collect::<Vec<i32>>())?;
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "scatter",
            "scatter",
            "Random points on the polygons of a surface, even by area, with `N` and `id`.",
        )
        .input("surface", ValueType::Geometry)
        .param(
            ParamDef::int("count", 100)
                .range(0.0, 100_000.0)
                .doc("Number of points, when `density` is 0."),
        )
        .param(
            ParamDef::float("density", 0.0)
                .range(0.0, 10.0)
                .doc("Points per square metre. 0 uses `count` instead."),
        )
        .param(ParamDef::int("seed", 0).doc("Changes the positions."))
        .cook(|c| {
            let surface = c.geometry("surface")?;
            let positions = surface.positions();
            // Triangles of every polygon, as fans, with running total area.
            let (mut triangles, mut total) = (Vec::new(), 0.0f64);
            for prim in (0..surface.num_prims()).filter(|&p| surface.prim_kind(p) == PrimKind::Polygon) {
                let points = surface.prim_points(prim);
                for pair in points[1..].windows(2) {
                    let [a, b, d] = [points[0], pair[0], pair[1]].map(|i| positions[i as usize]);
                    total += 0.5 * (b - a).cross(d - a).length() as f64;
                    triangles.push((total, a, b, d));
                }
            }
            let density = c.f64("density");
            let count = if density > 0.0 {
                (density * total).round() as usize
            } else {
                c.usize("count")
            };
            if count > 20_000_000 {
                return Err(format!("{count} points is too many; lower `density` or `count`").into());
            }
            let seed = c.seed("seed");
            let (mut points, mut normals) = (Vec::with_capacity(count), Vec::with_capacity(count));
            for i in 0..if triangles.is_empty() { 0 } else { count } {
                // Each point depends only on its index, so counts can grow without moving earlier points.
                let random = |k: u32| rand01(seed, i as u32 * 3 + k);
                let pick = random(0) as f64 * total;
                let (_, a, b, d) = triangles[triangles.partition_point(|t| t.0 <= pick).min(triangles.len() - 1)];
                let (mut u, mut v) = (random(1), random(2));
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                points.push(a + (b - a) * u + (d - a) * v);
                normals.push((b - a).cross(d - a).normalize_or(Vec3::Y));
            }
            let mut geo = Geometry::from_points(points);
            geo.points_mut().set(names::N, normals)?;
            let ids = (0..geo.num_points() as i32).collect();
            geo.points_mut().set(names::ID, ids)?;
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "copy_to_points",
            "scatter",
            "Places a packed instance of the geometry on every point. Reads the point attributes `pscale`, `scale`, `orient`, `Cd`, `id` and `variant`.",
        )
        .multi_input("geometry", ValueType::Geometry)
        .input("points", ValueType::Geometry)
        .param(ParamDef::bool("align_to_normal", false).doc("Tilt each copy so its +Y follows the point's `N`. Ignored where `orient` exists."))
        .param(ParamDef::bool("random_yaw", false).doc("Turn each copy about its own +Y by a random angle, so repeats are harder to spot."))
        .param(ParamDef::bool("pack", true).doc("Keep the copies as instances. Turn off to get real, editable geometry."))
        .param(ParamDef::int("seed", 0).doc("Changes which variant each point gets, when the points have no `variant`."))
        .cook(|c| {
            // Every wired geometry is a variant. One that is only packed
            // instances (such as `foreach` in pack mode) gives a variant per instance.
            let mut variants: Vec<(Arc<Geometry>, Mat4)> = Vec::new();
            for geo in c.all::<Arc<Geometry>>("geometry")? {
                if geo.num_points() == 0 && !geo.instances.is_empty() {
                    let instances = &geo.instances;
                    let pairs = instances.prototype_ids().iter().zip(instances.transforms());
                    variants.extend(pairs.map(|(&id, transform)| (instances.prototypes()[id as usize].clone(), *transform)));
                } else {
                    variants.push((geo, Mat4::IDENTITY));
                }
            }
            if variants.is_empty() {
                return Err("input `geometry` needs at least one geometry to copy".into());
            }
            let points = c.geometry("points")?;
            let attribs = points.points();
            let pscale = attribs.get::<f32>(names::PSCALE);
            let scale = attribs.get::<Vec3>(names::SCALE);
            let orient = attribs.get::<Vec4>(names::ORIENT);
            let normal = attribs.get::<Vec3>(names::N).filter(|_| c.bool("align_to_normal"));
            let ids = attribs.get::<i32>(names::ID);
            let chosen = attribs.get::<i32>(names::VARIANT);
            let (seed, random_yaw) = (c.seed("seed"), c.bool("random_yaw"));

            let mut out = Geometry::new();
            let prototypes: Vec<u32> = variants.iter().map(|(geo, _)| out.instances.add_prototype(geo.clone())).collect();
            let mut variant_of = Vec::with_capacity(points.num_points());
            out.instances.extend(points.positions().iter().enumerate().map(|(i, &position)| {
                let id = ids.map_or(i as i32, |ids| ids[i]);
                let variant = match chosen {
                    Some(chosen) => chosen[i].rem_euclid(variants.len() as i32) as usize,
                    None => hash_coords(seed, id, 0, 0) as usize % variants.len(),
                };
                variant_of.push(variant as i32);
                let rotation = match (orient, normal) {
                    (Some(orient), _) => Quat::from_vec4(orient[i]).normalize(),
                    (None, Some(normal)) => Quat::from_rotation_arc(Vec3::Y, normal[i].normalize_or(Vec3::Y)),
                    (None, None) => Quat::IDENTITY,
                };
                let rotation = match random_yaw {
                    true => rotation * Quat::from_rotation_y(unit_f32(hash_coords(seed, id, 1, 0)) * std::f32::consts::TAU),
                    false => rotation,
                };
                let size = scale.map_or(Vec3::ONE, |s| s[i]) * pscale.map_or(1.0, |s| s[i]);
                (prototypes[variant], Mat4::from_scale_rotation_translation(size, rotation, position) * variants[variant].1)
            }));
            out.instances.attribs.set(names::VARIANT, variant_of)?;
            out.instances.attribs.set(names::ID, ids.map_or_else(|| (0..points.num_points() as i32).collect(), <[i32]>::to_vec))?;
            if let Some(tint) = attribs.get::<Vec3>(names::CD) {
                out.instances.attribs.set(names::CD, tint.to_vec())?;
            }
            if c.bool("pack") { Ok(out.into()) } else { Ok(Arc::new(out).realize()?.into()) }
        }),
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::{cook_error, cook_geometry};
    use wurld_core::{Quat, Vec3, Vec4};

    const GROUND: &str = r#""ground": { "type": "grid", "params": { "size": [10, 0, 4], "columns": 3, "rows": 1 } }"#;

    #[test]
    fn scatter_covers_the_surface_evenly() {
        let graph = |params: &str| {
            format!(
                r#"{{ {GROUND}, "out": {{ "type": "scatter", "inputs": {{ "surface": "ground" }}, "params": {{ {params} }} }} }}"#
            )
        };
        let geo = cook_geometry(&graph(r#""count": 4000, "seed": 3"#));
        assert_eq!(geo.num_points(), 4000);
        let positions = geo.positions();
        assert!(
            positions
                .iter()
                .all(|p| p.x.abs() <= 5.0 && p.z.abs() <= 2.0 && p.y == 0.0)
        );
        let east = positions.iter().filter(|p| p.x > 0.0).count();
        let south = positions.iter().filter(|p| p.z > 0.0).count();
        assert!(
            (1850..2150).contains(&east) && (1850..2150).contains(&south),
            "{east} east, {south} south"
        );
        assert_eq!(geo.points().get::<Vec3>("N").unwrap()[17], Vec3::Y);
        assert_eq!(geo.points().get::<i32>("id").unwrap()[17], 17);

        // More points keep the earlier ones; another seed moves them; density counts by area.
        assert_eq!(
            cook_geometry(&graph(r#""count": 10, "seed": 3"#)).positions(),
            &positions[..10]
        );
        assert_ne!(
            cook_geometry(&graph(r#""count": 10, "seed": 4"#)).positions(),
            &positions[..10]
        );
        assert_eq!(cook_geometry(&graph(r#""density": 2.5"#)).num_points(), 100);
    }

    #[test]
    fn copies_are_instances_with_point_transforms() {
        let graph = |pack: bool| {
            format!(
                r#"{{ {GROUND},
                "points": {{ "type": "scatter", "inputs": {{ "surface": "ground" }}, "params": {{ "count": 50 }} }},
                "sized": {{ "type": "wrangle", "inputs": {{ "in": "points" }}, "params": {{ "code": "@pscale = 2; @Cd = vec3(1, 0.5, 0.25);" }} }},
                "post": {{ "type": "box", "params": {{ "size": [0.1, 1, 0.1], "centre": [0, 0.5, 0] }} }},
                "rock": {{ "type": "box" }},
                "out": {{ "type": "copy_to_points", "inputs": {{ "geometry": ["post", "rock"], "points": "sized" }}, "params": {{ "pack": {pack} }} }} }}"#
            )
        };
        let packed = cook_geometry(&graph(true));
        assert_eq!(
            (
                packed.num_points(),
                packed.instances.len(),
                packed.instances.prototypes().len()
            ),
            (0, 50, 2)
        );
        let variants = packed.instances.attribs.get::<i32>("variant").unwrap();
        let posts = variants.iter().filter(|&&v| v == 0).count();
        assert!((10..40).contains(&posts), "both variants are used: {posts} posts");
        assert_eq!(
            packed.instances.attribs.get::<Vec3>("Cd").unwrap()[0],
            Vec3::new(1.0, 0.5, 0.25)
        );
        assert_eq!(packed.instances.transforms()[0].x_axis.x, 2.0);
        // Posts stand on the ground: they are 2 m tall after pscale.
        assert_eq!((packed.bounds().min.y, packed.bounds().max.y), (-1.0, 2.0));

        let real = cook_geometry(&graph(false));
        assert_eq!((real.num_points(), real.instances.len()), (50 * 8, 0));
        assert_eq!(real.bounds(), packed.bounds());
    }

    #[test]
    fn foreach_variants_and_normals() {
        let geo = cook_geometry(
            r#"{ "wall": { "type": "transform", "inputs": { "in": "grid" }, "params": { "rotate": [0, 0, -90] } },
                 "grid": { "type": "grid", "params": { "columns": 1, "rows": 1 } },
                 "points": { "type": "scatter", "inputs": { "surface": "wall" }, "params": { "count": 30 } },
                 "spike": { "type": "box", "params": { "size": [0.1, "=1 + $ITER", 0.1], "centre": [0, "=(1 + $ITER) / 2", 0] } },
                 "spikes": { "type": "foreach", "inputs": { "body": "spike" }, "params": { "count": 3, "mode": "pack" } },
                 "out": { "type": "copy_to_points", "inputs": { "geometry": "spikes", "points": "points" }, "params": { "align_to_normal": true } } }"#,
        );
        assert_eq!((geo.instances.len(), geo.instances.prototypes().len()), (30, 3));
        // The wall faces +X, so spikes up to 3 m long point along +X.
        let bounds = geo.bounds();
        assert!(
            (bounds.max.x - 3.0).abs() < 1e-4 && bounds.min.x.abs() < 0.1,
            "{bounds:?}"
        );
        // Yaw turns copies about their own up axis, so the spikes still point along +X.
        let nodes = |yaw: bool| {
            format!(
                r#"{{ "at": {{ "type": "line", "params": {{ "points": 2 }} }}, "plank": {{ "type": "box", "params": {{ "size": [4, 1, 0.2] }} }},
                     "out": {{ "type": "copy_to_points", "inputs": {{ "geometry": "plank", "points": "at" }}, "params": {{ "random_yaw": {yaw} }} }} }}"#
            )
        };
        let (plain, turned) = (cook_geometry(&nodes(false)), cook_geometry(&nodes(true)));
        assert_ne!(plain.instances.transforms(), turned.instances.transforms());
        assert_eq!((plain.bounds().size().y, turned.bounds().size().y), (2.0, 2.0));
        assert!(turned.bounds().size().z > 0.3);
        assert!(
            cook_error(
                r#"{ "p": { "type": "box" }, "out": { "type": "copy_to_points", "inputs": { "points": "p" } } }"#
            )
            .contains("at least one geometry")
        );
    }
    #[test]
    fn points_reads_a_table_of_positions_and_attributes() {
        let geo = cook_geometry(
            r#"{ "out": { "type": "points", "params": { "points": "1 2 90 3 1.5, 4 5 0 7 2", "columns": "x z yaw variant pscale" } } }"#,
        );
        assert_eq!((geo.num_points(), geo.num_prims()), (2, 0));
        assert_eq!(geo.positions()[1], Vec3::new(4.0, 0.0, 5.0));
        assert_eq!(geo.points().get::<i32>("variant").unwrap(), &[3, 7]);
        assert_eq!(geo.points().get::<f32>("pscale").unwrap(), &[1.5, 2.0]);
        assert_eq!(geo.points().get::<i32>("id").unwrap(), &[0, 1]);
        // Bearing 90 faces east: the copy's +Z turns to +X.
        let q = geo.points().get::<Vec4>("orient").unwrap()[0];
        let front = Quat::from_xyzw(q.x, q.y, q.z, q.w) * Vec3::Z;
        assert!((front - Vec3::X).length() < 1e-5, "{front:?}");
        assert!(
            cook_error(r#"{ "out": { "type": "points", "params": { "points": "1 2 3", "columns": "x z" } } }"#)
                .contains("3 numbers for 2 columns")
        );
    }
}
