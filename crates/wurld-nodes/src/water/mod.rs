//! Rivers, lakes and the sea: water surfaces for a scene.
//!
//! A water node returns the still surface as polygons, with the water's look
//! in detail attributes (`water_name`, `water_color`, `water_clarity`,
//! `wave_height`, `wave_length`, `water_flow`). Wired to the `water` input of
//! `scene_output`, each becomes a `WaterSurface` of the scene, which the
//! renderers draw with waves, reflection and depth colour. A river also
//! carries point attributes `v`, its flow in metres per second, and
//! `water_st`, distances across and along the current in metres.

use crate::curve::shapes::{centroid, ear_clip, resample, shapes, xz};
use std::sync::Arc;
use wurld_core::{AttribClass, Geometry, HeightField, Vec2, Vec3, WaterSurface, names};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};

/// The parameters every water node shares.
fn look(def: NodeDef, name: &str, color: [f64; 3], clarity: f64, wave_height: f64, wave_length: f64) -> NodeDef {
    def.param(ParamDef::string("name", name).doc("Name of the water surface in the scene."))
        .param(ParamDef::color("color", color).doc("The colour the water takes on with depth."))
        .param(
            ParamDef::float("clarity", clarity)
                .range(0.05, 50.0)
                .doc("Depth in metres at which the bed is half hidden."),
        )
        .param(
            ParamDef::float("wave_height", wave_height)
                .range(0.0, 5.0)
                .doc("Height of the waves in metres."),
        )
        .param(
            ParamDef::float("wave_length", wave_length)
                .range(0.05, 200.0)
                .doc("Length of the dominant wave in metres."),
        )
}

/// Writes the look of the water into the surface's detail attributes.
fn tag(geo: &mut Geometry, c: &Cook, flow: Vec2) -> Result<(), CookError> {
    let detail = geo.attribs_mut(AttribClass::Detail);
    detail.set_constant_str("water_name", c.str("name"));
    detail.set("water_color", vec![c.vec3("color")])?;
    detail.set("water_clarity", vec![c.f32("clarity")])?;
    detail.set("wave_height", vec![c.f32("wave_height")])?;
    detail.set("wave_length", vec![c.f32("wave_length")])?;
    detail.set("water_flow", vec![flow])?;
    Ok(())
}

/// The scene's water surface for a geometry made by a water node. Geometry
/// without the detail attributes becomes still, clear water named `fallback`.
pub(crate) fn surface(geo: Arc<Geometry>, fallback: &str) -> WaterSurface {
    let detail = geo.attribs(AttribClass::Detail);
    let number = |name: &str, default: f32| {
        detail
            .get::<f32>(name)
            .and_then(|v| v.first().copied())
            .unwrap_or(default)
    };
    WaterSurface {
        name: detail
            .strings("water_name")
            .filter(|s| !s.is_empty())
            .map_or(fallback.to_owned(), |s| s.get(0).to_owned()),
        color: detail
            .get::<Vec3>("water_color")
            .and_then(|v| v.first().copied())
            .unwrap_or(Vec3::new(0.03, 0.09, 0.1)),
        clarity: number("water_clarity", 2.0),
        wave_height: number("wave_height", 0.02),
        wave_length: number("wave_length", 1.0),
        flow: detail
            .get::<Vec2>("water_flow")
            .and_then(|v| v.first().copied())
            .unwrap_or(Vec2::ZERO),
        surface: geo,
    }
}

pub fn register(registry: &mut Registry) {
    registry.add(
        look(
            NodeDef::new(
                "water_river",
                "water",
                "A river surface along curves: a ribbon that follows the stream bed down and never climbs. Wire the terrain the bed was carved into and the level sits `depth` above the bed; without it the curve's own heights are used. A curve's `width` attribute overrides `width`.",
            )
            .input("curve", ValueType::Geometry)
            .optional_input("terrain", ValueType::HeightField)
            .param(ParamDef::float("width", 6.0).range(0.1, 500.0).doc("Width of the water in metres."))
            .param(ParamDef::float("depth", 0.4).range(0.0, 20.0).doc("Height of the surface above the bed under the line (or above the curve), in metres."))
            .param(ParamDef::float("margin", 0.5).range(0.0, 20.0).doc("Extra width on each side, so the surface tucks into the banks, in metres."))
            .param(ParamDef::float("spacing", 4.0).range(0.2, 100.0).doc("Distance between cross sections, in metres."))
            .param(ParamDef::int("smooth", 10).range(0.0, 64.0).doc("Passes of smoothing of the level along the stream."))
            .param(ParamDef::float("speed", 0.6).range(0.0, 10.0).doc("Speed of the flow along the curve in metres per second. Water runs towards the lower end.")),
            "river",
            [0.05, 0.09, 0.06],
            1.2,
            0.03,
            0.9,
        )
        .cook(|c| {
            let curve = c.geometry("curve")?;
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            let (depth, margin, speed) = (c.f32("depth"), c.f32("margin"), c.f32("speed"));
            let mut geo = Geometry::new();
            let (mut uvs, mut velocities, mut stream) = (Vec::new(), Vec::new(), Vec::new());
            let mut mean_flow = Vec2::ZERO;
            for shape in shapes(&curve).into_iter().filter(|s| !s.closed) {
                let half = shape.width.unwrap_or(c.f32("width")) / 2.0 + margin;
                let path = resample(&shape.points, false, c.f32("spacing").max(0.05));
                let n = path.len();
                let mut levels: Vec<f32> = match &terrain {
                    Some(t) => path.iter().map(|p| t.height().cubic(p.x, p.z) + depth).collect(),
                    None => path.iter().map(|p| p.y + depth).collect(),
                };
                // Water only runs down: hold the lowest level so far from the high end.
                let downstream = levels[0] >= levels[n - 1];
                let order: Vec<usize> = if downstream { (0..n).collect() } else { (0..n).rev().collect() };
                let mut low = f32::MAX;
                for &i in &order {
                    low = low.min(levels[i]);
                    levels[i] = low;
                }
                crate::terrain::shape::smooth_levels(&mut levels, c.usize("smooth"));
                let first = geo.num_points() as u32;
                let sign = if downstream { 1.0 } else { -1.0 };
                let mut along = 0.0;
                for i in 0..n {
                    let forward = (xz(path[(i + 1).min(n - 1)]) - xz(path[i.saturating_sub(1)])).normalize_or(Vec2::NEG_Y);
                    let right = Vec2::new(-forward.y, forward.x);
                    if i > 0 {
                        along += xz(path[i]).distance(xz(path[i - 1]));
                    }
                    let flow = forward * (speed * sign);
                    mean_flow += flow;
                    for side in [-1.0, 1.0] {
                        let p = xz(path[i]) + right * side * half;
                        geo.add_point(Vec3::new(p.x, levels[i], p.y));
                        uvs.push(Vec2::new(side * 0.5 + 0.5, along / (2.0 * half)));
                        // Constant-speed advection around a bend without stretching a world-space
                        // offset by the amount of time the viewer has been open.
                        stream.push(Vec2::new(side * half, along) * sign);
                        velocities.push(Vec3::new(flow.x, 0.0, flow.y));
                    }
                    if i > 0 {
                        let k = first + 2 * i as u32;
                        // Left and right of the section before, then of this one: facing up.
                        geo.add_polygon(&[k - 2, k - 1, k + 1, k]);
                    }
                }
            }
            if geo.num_prims() == 0 {
                return Err("input `curve` has no polyline to run a river along".into());
            }
            let sections = (geo.num_points() / 2).max(1) as f32;
            geo.points_mut().set(names::UV, uvs)?;
            geo.points_mut().set(names::V, velocities)?;
            geo.points_mut().set("water_st", stream)?;
            let up = vec![Vec3::Y; geo.num_points()];
            geo.points_mut().set(names::N, up)?;
            tag(&mut geo, c, mean_flow / sections)?;
            Ok(geo.into())
        }),
    );
    registry.add(
        look(
            NodeDef::new(
                "water_lake",
                "water",
                "A still water surface: inside the `outline`s if they are wired, or else wherever the `terrain` lies below `level`.",
            )
            .optional_input("outline", ValueType::Geometry)
            .optional_input("terrain", ValueType::HeightField)
            .param(ParamDef::choice("level_from", &["value", "outline", "terrain"]).doc(
                "Where the level comes from: `value` is the `level` parameter; `outline` is each outline's own height; `terrain` is the lowest ground under each outline, plus `depth`.",
            ))
            .param(ParamDef::float("level", 0.0).doc("Height of the surface in metres, for `value`."))
            .param(ParamDef::float("depth", 0.5).range(0.0, 50.0).doc("Height of the surface above the lowest ground, for `terrain`, in metres."))
            .param(ParamDef::float("grow", 0.5).range(0.0, 20.0).doc("Without an outline: how far the surface reaches into the shore, in cells, so its edge is hidden in the ground.")),
            "lake",
            [0.03, 0.08, 0.07],
            1.5,
            0.015,
            0.6,
        )
        .cook(|c| {
            let outline = c.opt::<Arc<Geometry>>("outline")?;
            let terrain = c.opt::<Arc<HeightField>>("terrain")?;
            let (from, level, depth) = (c.str("level_from"), c.f32("level"), c.f32("depth"));
            let mut geo = Geometry::new();
            match (&outline, &terrain) {
                (Some(outline), _) => {
                    for shape in shapes(outline).into_iter().filter(|s| s.points.len() >= 3) {
                        let y = match (from, &terrain) {
                            ("outline", _) => centroid(&shape.points).y,
                            ("terrain", Some(t)) => {
                                shape.points.iter().map(|p| t.height().cubic(p.x, p.z)).fold(f32::MAX, f32::min) + depth
                            }
                            ("terrain", None) => return Err("`level_from` is `terrain`, but no terrain is wired".into()),
                            _ => level,
                        };
                        let first = geo.add_points(shape.points.iter().map(|p| Vec3::new(p.x, y, p.z)));
                        for [a, b, d] in ear_clip(&shape.flat()) {
                            geo.add_polygon(&[first + a, first + b, first + d]);
                        }
                    }
                }
                (None, Some(t)) => {
                    // One quad per cell that is under water, or beside one that is.
                    let (grid, height) = (t.grid(), t.height());
                    let reach = c.f32("grow").ceil().max(0.0) as i32;
                    let wet = |i: i32, j: i32| {
                        (-reach..=reach).any(|dj| (-reach..=reach).any(|di| height.at(i + di, j + dj) < level))
                    };
                    let (w, h) = (grid.nx as usize + 1, grid.nz as usize + 1);
                    let mut corners = vec![u32::MAX; w * h];
                    for j in 0..grid.nz {
                        for i in 0..grid.nx {
                            if !wet(i as i32, j as i32) {
                                continue;
                            }
                            // North-west, south-west, south-east, north-east: facing up.
                            let quad = [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)].map(|(x, z)| {
                                let slot = &mut corners[z as usize * w + x as usize];
                                if *slot == u32::MAX {
                                    let p = grid.min + Vec2::new(x as f32, z as f32) * grid.cell;
                                    *slot = geo.add_point(Vec3::new(p.x, level, p.y));
                                }
                                *slot
                            });
                            geo.add_polygon(&quad);
                        }
                    }
                }
                (None, None) => return Err("wire an `outline`, a `terrain`, or both".into()),
            }
            let up = vec![Vec3::Y; geo.num_points()];
            geo.points_mut().set(names::N, up)?;
            tag(&mut geo, c, Vec2::ZERO)?;
            Ok(geo.into())
        }),
    );
    registry.add(
        look(
            NodeDef::new(
                "water_ocean",
                "water",
                "The sea: a level square of water out to the horizon. The land hides it wherever the ground is higher.",
            )
            .param(ParamDef::float("level", 0.0).doc("Sea level in metres."))
            .param(
                ParamDef::float("size", 40000.0)
                    .range(10.0, 200000.0)
                    .doc("Width of the square in metres."),
            )
            .param(ParamDef::vec3("centre", [0.0; 3]).doc("Middle of the square (x and z are read)."))
            .param(
                ParamDef::int("divisions", 8)
                    .range(1.0, 512.0)
                    .doc("Quads along each side."),
            )
            .param(
                ParamDef::float("swell_bearing", 100.0)
                    .range(0.0, 360.0)
                    .doc("Compass bearing the waves travel towards, in degrees: 0 north, 90 east."),
            )
            .param(
                ParamDef::float("swell_speed", 2.0)
                    .range(0.0, 30.0)
                    .doc("Speed the wave pattern travels at, in metres per second."),
            ),
            "ocean",
            [0.01, 0.06, 0.1],
            8.0,
            0.6,
            40.0,
        )
        .cook(|c| {
            let (level, size, centre) = (c.f32("level"), c.f32("size"), c.vec3("centre"));
            let n = c.usize("divisions").clamp(1, 2048) as u32;
            let mut geo = Geometry::new();
            let corner = Vec2::new(centre.x, centre.z) - size / 2.0;
            geo.add_points((0..=n).flat_map(|j| {
                (0..=n).map(move |i| {
                    let p = corner + Vec2::new(i as f32, j as f32) * (size / n as f32);
                    Vec3::new(p.x, level, p.y)
                })
            }));
            for j in 0..n {
                for i in 0..n {
                    let k = j * (n + 1) + i;
                    geo.add_polygon(&[k, k + n + 1, k + n + 2, k + 1]);
                }
            }
            let up = vec![Vec3::Y; geo.num_points()];
            geo.points_mut().set(names::N, up)?;
            let bearing = c.f32("swell_bearing").to_radians();
            let heading = Vec2::new(wurld_core::math::sin(bearing), -wurld_core::math::cos(bearing));
            tag(&mut geo, c, heading * c.f32("swell_speed"))?;
            Ok(geo.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::surface;
    use crate::testing::{cook_error, cook_geometry};
    use wurld_core::{Vec2, Vec3};

    const VALLEY: &str = r#""flat": { "type": "hf_create", "params": { "size": [200, 0, 200], "cell": 2 } },
        "base": { "type": "hf_wrangle", "inputs": { "in": "flat" }, "params": { "code": "@height = 20 + @P.x * 0.1 + abs(@P.z) * 0.2;" } },
        "line": { "type": "curve", "params": { "points": "80 0, 0 0, -80 0", "width": 6 } }"#;

    #[test]
    fn river_follows_the_bed_downhill() {
        let geo = cook_geometry(&format!(
            r#"{{ {VALLEY}, "out": {{ "type": "water_river", "inputs": {{ "curve": "line", "terrain": "base" }},
                "params": {{ "depth": 0.5, "margin": 1, "speed": 2, "name": "burn" }} }} }}"#
        ));
        assert_eq!((geo.num_points(), geo.num_prims()), (82, 40));
        let p = geo.positions();
        for pair in p.chunks(2) {
            assert_eq!(pair[0].y, pair[1].y, "each section is level");
            assert!((pair[0].z - pair[1].z).abs() > 7.99, "6 m wide plus margins");
            let bed = 20.0 + pair[0].x * 0.1;
            assert!(
                (pair[0].y - (bed + 0.5)).abs() < 0.35,
                "at {}: {} over a bed at {bed}",
                pair[0].x,
                pair[0].y
            );
        }
        assert!(
            p.chunks(2)
                .collect::<Vec<_>>()
                .windows(2)
                .all(|w| w[1][0].y <= w[0][0].y + 1e-5),
            "never climbs"
        );
        assert!((0..40).all(|prim| geo.prim_area_normal(prim).y > 0.0), "faces up");
        // Water runs west, down the slope.
        let v = geo.points().get::<Vec3>("v").unwrap();
        assert!(v.iter().all(|v| (v.x + 2.0).abs() < 1e-4 && v.z.abs() < 1e-4));
        let st = geo.points().get::<Vec2>("water_st").unwrap();
        assert_eq!(st[0], Vec2::new(-4.0, 0.0));
        assert!((st[81] - Vec2::new(4.0, 160.0)).length() < 1e-3);
        let water = surface(geo.clone(), "x");
        assert_eq!(water.name, "burn");
        assert!((water.flow - Vec2::new(-2.0, 0.0)).length() < 1e-4);
        assert!(water.clarity > 0.0 && water.wave_length > 0.0);

        // Drawn from the low end, it still runs to the low end.
        let reversed = cook_geometry(&format!(
            r#"{{ {VALLEY}, "up": {{ "type": "curve", "params": {{ "points": "-80 0, 80 0" }} }},
                 "out": {{ "type": "water_river", "inputs": {{ "curve": "up", "terrain": "base" }}, "params": {{ "speed": 1 }} }} }}"#
        ));
        assert!(reversed.points().get::<Vec3>("v").unwrap().iter().all(|v| v.x < -0.99));
        let st = reversed.points().get::<Vec2>("water_st").unwrap();
        assert!(st[0].x > st[1].x && st[0].y > st[2].y, "both axes turn with the flow");
        // Without terrain, the curve's own heights are the bed.
        let own = cook_geometry(
            r#"{ "line": { "type": "curve", "params": { "points": "0 5 0, 0 3 40", "components": "xyz" } },
                 "out": { "type": "water_river", "inputs": { "curve": "line" }, "params": { "depth": 1, "smooth": 0 } } }"#,
        );
        assert_eq!((own.positions()[0].y, own.positions().last().unwrap().y), (6.0, 4.0));
    }

    #[test]
    fn lake_fills_outlines_and_hollows() {
        let pond = cook_geometry(&format!(
            r#"{{ {VALLEY}, "edge": {{ "type": "curve", "params": {{ "points": "0 0, 30 0, 30 10, 10 10, 10 30, 0 30", "closed": true, "y": 4 }} }},
                 "out": {{ "type": "water_lake", "inputs": {{ "outline": "edge" }}, "params": {{ "level": 12 }} }} }}"#
        ));
        assert_eq!(pond.num_prims(), 4, "a concave outline is triangulated");
        assert!(pond.positions().iter().all(|p| p.y == 12.0));
        let area: f32 = (0..4).map(|prim| pond.prim_area_normal(prim).y / 2.0).sum();
        assert!((area - 500.0).abs() < 1e-2);
        assert_eq!(surface(pond.clone(), "x").name, "lake");
        let own = cook_geometry(&format!(
            r#"{{ {VALLEY}, "edge": {{ "type": "curve", "params": {{ "points": "0 0, 30 0, 30 10", "closed": true, "y": 4 }} }},
                 "out": {{ "type": "water_lake", "inputs": {{ "outline": "edge", "terrain": "base" }}, "params": {{ "level_from": "terrain", "depth": 1 }} }} }}"#
        ));
        assert!(
            (own.positions()[0].y - 21.0).abs() < 0.3,
            "lowest ground under the outline is 20 m"
        );

        // Flooding the valley to 16 m covers only its low, western end.
        let flood = cook_geometry(&format!(
            r#"{{ {VALLEY}, "out": {{ "type": "water_lake", "inputs": {{ "terrain": "base" }}, "params": {{ "level": 16, "grow": 1 }} }} }}"#
        ));
        assert!(flood.num_prims() > 100);
        let b = flood.bounds();
        assert!(b.max.x < -35.0 && b.max.x > -45.0 && b.min.x == -100.0, "{b:?}");
        assert!(
            (0..flood.num_prims())
                .step_by(13)
                .all(|prim| flood.prim_area_normal(prim).y > 0.0)
        );
        assert!(cook_error(r#"{ "out": { "type": "water_lake" } }"#).contains("wire an `outline`"));
    }

    #[test]
    fn ocean_is_a_level_square_with_swell() {
        let sea = cook_geometry(
            r#"{ "out": { "type": "water_ocean", "params": { "level": -1, "size": 1000, "divisions": 4, "swell_bearing": 90, "swell_speed": 3 } } }"#,
        );
        assert_eq!((sea.num_points(), sea.num_prims()), (25, 16));
        assert_eq!(
            (sea.bounds().min, sea.bounds().max),
            (Vec3::new(-500.0, -1.0, -500.0), Vec3::new(500.0, -1.0, 500.0))
        );
        assert!((0..16).all(|prim| sea.prim_area_normal(prim).y > 0.0));
        let water = surface(sea, "x");
        assert!(
            (water.flow - Vec2::new(3.0, 0.0)).length() < 1e-4,
            "east: {}",
            water.flow
        );
        assert_eq!(water.name, "ocean");
    }
}
