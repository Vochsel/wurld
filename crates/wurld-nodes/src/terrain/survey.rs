//! Legacy surveys (`geo.json` beside `geo.bin`) as node inputs: the measured
//! ground, the mapped features and the tree tops.
//!
//! The files are read through [`wurld_graph::Cook::data`], so a place names
//! them by their path in the library and they load the same natively and in
//! wasm.

use super::{check_name, set_layer};
use crate::curve::shapes::signed_area2;
use std::collections::BTreeSet;
use wurld_core::field::Grid;
use wurld_core::math::{lerp, smoothstep};
use wurld_core::{AttribClass, Field, Geometry, HeightField, PrimKind, StrColumn, Vec2, Vec3, names};
use wurld_graph::{Cook, CookError, NodeDef, ParamDef, Registry, ValueType};
use wurld_io::survey::{Feature, Shape, Survey};

/// Reads the survey in a library folder such as `places/teven/survey`.
fn read_survey(c: &Cook, folder: &str) -> Result<Survey, CookError> {
    let folder = folder.trim_end_matches('/');
    let json = c.data(&format!("{folder}/geo.json"))?;
    let bin = c.data(&format!("{folder}/geo.bin"))?;
    let text = std::str::from_utf8(&json).map_err(|e| format!("{folder}/geo.json is not text: {e}"))?;
    Ok(wurld_io::survey::read_survey(text, &bin)?)
}

/// The two files of the survey a node's `path` names, so that their contents
/// are part of the node's hash.
fn survey_files(params: &wurld_graph::Params) -> Vec<String> {
    let folder = params.str("path").trim_end_matches('/');
    vec![format!("{folder}/geo.json"), format!("{folder}/geo.bin")]
}

fn path_param() -> ParamDef {
    ParamDef::string("path", "")
        .doc("The survey's folder in the library, holding `geo.json` and `geo.bin`: `places/teven/survey`.")
}

/// One term of a `where` filter: a tag key, the values it may have, and
/// whether the term must hold or must not.
struct Term {
    key: String,
    values: Vec<String>,
    wanted: bool,
}

fn parse_where(text: &str) -> Vec<Term> {
    text.split(',')
        .map(str::trim)
        .filter(|term| !term.is_empty())
        .map(|term| {
            let (wanted, term) = match term.strip_prefix('!') {
                Some(rest) => (false, rest.trim()),
                None => (true, term),
            };
            let (key, values) = match term.split_once('=') {
                Some((key, values)) => (key.trim(), values.split('|').map(|v| v.trim().to_owned()).collect()),
                None => (term, Vec::new()),
            };
            Term {
                key: key.to_owned(),
                values,
                wanted,
            }
        })
        .collect()
}

fn matches(feature: &Feature, terms: &[Term]) -> bool {
    terms.iter().all(|term| {
        let found = if term.key == "id" {
            term.values.contains(&feature.id.to_string())
        } else {
            match feature.tags.get(&term.key) {
                Some(value) => term.values.is_empty() || term.values.contains(value),
                None => false,
            }
        };
        found == term.wanted
    })
}

pub(super) fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "survey_terrain",
            "terrain",
            "The measured ground of a legacy survey as a heightfield: the fine `near` grid in the middle, eased into the coarse `far` grid beyond it. Also brings the layers `canopy` (tree height in metres) and `cover` (land cover class) where the survey has them.",
        )
        .output(ValueType::HeightField)
        .param(path_param())
        .reads_data(survey_files)
        .param(ParamDef::float("span", 1600.0).range(100.0, 20000.0).doc("Width of the square to read, centred on the site, in metres."))
        .param(ParamDef::float("cell", 4.0).range(0.25, 100.0).doc("Cell size of the result in metres. The survey is resampled smoothly."))
        .param(ParamDef::float("blend", 90.0).range(1.0, 1000.0).doc("Width of the band at the edge of the near grid where it eases into the far grid, in metres."))
        .cook(|c| {
            let survey = read_survey(c, c.str("path"))?;
            let (span, cell, blend) = (c.f32("span"), c.f32("cell"), c.f32("blend").max(1.0));
            let n = (span / cell).round();
            if !(1.0..=8192.0).contains(&n) {
                return Err(format!("`span` / `cell` gives {n} cells a side; it must be 1 to 8192").into());
            }
            let grid = Grid::square(span, n as u32);
            let (near, far) = (survey.grids.get("near"), survey.grids.get("far"));
            let height = match (near, far) {
                (Some(near), Some(far)) => {
                    let edge = near.grid().size().x / 2.0;
                    Field::from_fn(grid, |x, z| {
                        let k = smoothstep(edge - blend, edge - 8.0f32.min(blend / 2.0), x.abs().max(z.abs()));
                        if k >= 1.0 {
                            far.cubic(x, z)
                        } else if k <= 0.0 {
                            near.cubic(x, z)
                        } else {
                            lerp(near.cubic(x, z), far.cubic(x, z), k)
                        }
                    })
                }
                (Some(only), None) | (None, Some(only)) => Field::from_fn(grid, |x, z| only.cubic(x, z)),
                (None, None) => return Err("the survey has neither a `near` nor a `far` elevation grid".into()),
            };
            let mut terrain = HeightField::from_height(height);
            if let Some(canopy) = survey.grids.get("canopy") {
                set_layer(&mut terrain, "canopy", Field::from_fn(grid, |x, z| canopy.linear(x, z)).data().to_vec())?;
            }
            if let Some(cover) = survey.grids.get("cover") {
                // Classes are codes: take the nearest sample, never a blend.
                let source = cover.grid();
                let nearest = Field::from_fn(grid, |x, z| {
                    let p = (Vec2::new(x, z) - source.min) / source.cell;
                    cover.at(p.x.floor() as i32, p.y.floor() as i32)
                });
                set_layer(&mut terrain, "cover", nearest.data().to_vec())?;
            }
            Ok(terrain.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "survey_features",
            "curve",
            "Mapped features of a legacy survey as curves: roads, creeks and paths as polylines, outlines such as greens and bunkers as polygons, and poles or pins as points. Tags become string attributes named `tag_<key>`, and `feature` holds the map id.",
        )
        .param(path_param())
        .reads_data(survey_files)
        .param(ParamDef::string("where", "").doc(
            "Which features to take: terms separated by commas that must all hold. `waterway` has the tag; `golf=green` has that value; `highway=secondary|tertiary` has one of several; `id=1137320700|1137378091` picks by map id; a leading `!` negates: `!name=Eltham Road`. Empty takes everything.",
        ))
        .param(ParamDef::choice("shape", &["any", "lines", "outlines", "points"]).doc(
            "Keep only open lines, closed outlines, or points. A line whose ends meet counts as an outline.",
        ))
        .param(ParamDef::float("clip", 0.0).range(0.0, 20000.0).doc("Drop the points of lines further than this from the site's centre along x or z, in metres. 0 keeps all."))
        .param(ParamDef::float("y", 0.0).doc("Height given to every point, in metres. Use `hf_project` to drape them on the ground."))
        .cook(|c| {
            let survey = read_survey(c, c.str("path"))?;
            let terms = parse_where(c.str("where"));
            let (kind, clip, y) = (c.str("shape"), c.f32("clip"), c.f32("y"));
            let keep = |p: &Vec2| clip <= 0.0 || p.x.abs().max(p.y.abs()) < clip;
            let lift = |p: &Vec2| Vec3::new(p.x, y, p.y);

            let mut geo = Geometry::new();
            // Features that became primitives, and features that became loose points.
            let (mut drawn, mut loose): (Vec<&Feature>, Vec<&Feature>) = (Vec::new(), Vec::new());
            let mut loose_positions = Vec::new();
            for feature in survey.features.iter().filter(|f| matches(f, &terms)) {
                let (mut outline, closed) = match &feature.shape {
                    Shape::Point(p) => {
                        if matches!(kind, "any" | "points") && keep(p) {
                            loose_positions.push(lift(p));
                            loose.push(feature);
                        }
                        continue;
                    }
                    Shape::Line(line) => {
                        let closed = line.len() > 3 && line.first() == line.last();
                        let end = line.len() - usize::from(closed);
                        (line[..end].iter().filter(|p| keep(p)).copied().collect::<Vec<_>>(), closed)
                    }
                    // The first ring is the outline; holes are not represented.
                    Shape::Rings(rings) => match rings.first() {
                        Some(ring) => {
                            let end = ring.len() - usize::from(ring.len() > 3 && ring.first() == ring.last());
                            (ring[..end].iter().filter(|p| keep(p)).copied().collect(), true)
                        }
                        None => continue,
                    },
                };
                let wanted = match kind {
                    "lines" => !closed,
                    "outlines" => closed,
                    "points" => false,
                    _ => true,
                };
                if !wanted || outline.len() < if closed { 3 } else { 2 } {
                    continue;
                }
                if closed && signed_area2(&outline) > 0.0 {
                    outline.reverse(); // Outlines face up.
                }
                let first = geo.add_points(outline.iter().map(lift));
                let indices: Vec<u32> = (first..first + outline.len() as u32).collect();
                geo.add_prim(if closed { PrimKind::Polygon } else { PrimKind::Polyline }, &indices);
                drawn.push(feature);
            }
            let point_start = geo.add_points(loose_positions) as usize;

            // Tags as string attributes: on primitives for shapes, on points for point features.
            let tag_columns = |features: &[&Feature], pad_before: usize, total: usize| {
                let keys: BTreeSet<&str> = features.iter().flat_map(|f| f.tags.keys().map(String::as_str)).collect();
                let column = |value: &dyn Fn(&Feature) -> String| {
                    let mut column = StrColumn::constant(total, "");
                    for (i, feature) in features.iter().enumerate() {
                        column.set(pad_before + i, &value(feature));
                    }
                    column.into_column()
                };
                let mut columns = vec![("feature".to_owned(), column(&|f| f.id.to_string()))];
                for key in keys {
                    let name: String = key.chars().map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' }).collect();
                    columns.push((format!("tag_{name}"), column(&|f| f.tags.get(key).cloned().unwrap_or_default())));
                }
                columns
            };
            for (name, column) in tag_columns(&drawn, 0, geo.num_prims()) {
                geo.attribs_mut(AttribClass::Prim).insert(&name, column)?;
            }
            if !loose.is_empty() {
                for (name, column) in tag_columns(&loose, point_start, geo.num_points()) {
                    geo.points_mut().insert(&name, column)?;
                }
            }
            Ok(geo.into())
        }),
    );
    registry.add(
        NodeDef::new(
            "survey_trees",
            "scatter",
            "The tree tops of a legacy survey as points on the ground plane, with `height` and `crown` (crown radius) in metres and a stable `id`. Use `hf_project` to stand them on the ground.",
        )
        .param(path_param())
        .reads_data(survey_files)
        .param(ParamDef::float("radius", 0.0).range(0.0, 20000.0).doc("Keep trees within this distance of the site's centre along x and z, in metres. 0 keeps all."))
        .param(ParamDef::float("min_height", 0.0).range(0.0, 60.0).doc("Drop trees shorter than this, in metres."))
        .param(ParamDef::string("height_attribute", "height").doc("Name of the point attribute that receives the tree height."))
        .cook(|c| {
            let survey = read_survey(c, c.str("path"))?;
            let (radius, min_height) = (c.f32("radius"), c.f32("min_height"));
            check_name(c.str("height_attribute"))?;
            let kept: Vec<(usize, &[f32; 4])> = survey
                .trees
                .iter()
                .enumerate()
                .filter(|(_, t)| t[2] >= min_height && (radius <= 0.0 || t[0].abs().max(t[1].abs()) < radius))
                .collect();
            let mut geo = Geometry::from_points(kept.iter().map(|(_, t)| Vec3::new(t[0], 0.0, t[1])).collect());
            geo.points_mut().set(c.str("height_attribute"), kept.iter().map(|(_, t)| t[2]).collect::<Vec<f32>>())?;
            geo.points_mut().set("crown", kept.iter().map(|(_, t)| t[3]).collect::<Vec<f32>>())?;
            // The id is the row in the survey, so filters do not renumber trees.
            geo.points_mut().set(names::ID, kept.iter().map(|(i, _)| *i as i32).collect::<Vec<i32>>())?;
            Ok(geo.into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use wurld_core::{Geometry, HeightField, PrimKind, Vec3};
    use wurld_graph::{CookContext, Evaluator, Graph, MemoryResolver, Value};

    /// A survey of a 100 m site: a near grid rising to the east inside a far
    /// grid at 50 m, a canopy, land cover, two trees and five features.
    fn resolver() -> MemoryResolver {
        let json = r#"{ "id": "t", "name": "Test", "lat": -28.8, "lng": 153.5,
            "parts": { "near": { "at": 0, "type": "int16", "shape": [4, 4], "span": 100, "scale": 0.1 },
                       "far": { "at": 32, "type": "int16", "shape": [4, 4], "span": 400, "scale": 0.1 },
                       "canopy": { "at": 64, "type": "uint8", "shape": [2, 2], "span": 400, "scale": 0.5 },
                       "cover": { "at": 68, "type": "uint8", "shape": [2, 2], "span": 400 },
                       "trees": { "at": 72, "type": "int16", "shape": [2, 4], "scale": 0.1 } },
            "features": [ { "id": 7, "t": { "waterway": "stream", "name": "Long Creek" }, "l": [[-40, 0], [0, 10], [900, 20]] },
                          { "id": 8, "t": { "golf": "green" }, "l": [[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]] },
                          { "id": 6561002298, "t": { "power": "pole" }, "p": [1, 2] },
                          { "id": 10, "t": { "golf": "bunker" }, "l": [[20, 0], [20, 10], [30, 10], [20, 0]] },
                          { "id": 11, "t": { "leisure": "park" }, "rings": [[[0, 0], [0, 5], [5, 5]]] } ] }"#;
        let mut bin = Vec::new();
        for row in 0..4 {
            for column in 0..4i16 {
                let _ = row;
                bin.extend((column * 100).to_le_bytes()); // 0, 10, 20, 30 m from west to east
            }
        }
        bin.extend([500i16; 16].iter().flat_map(|v| v.to_le_bytes()));
        bin.extend([10u8, 20, 30, 40]);
        bin.extend([10u8, 30, 30, 10]);
        for v in [50i16, -70, 180, 45, 3000, 0, 60, 20] {
            bin.extend(v.to_le_bytes());
        }
        let mut resolver = MemoryResolver::new();
        resolver.insert_data("places/t/survey/geo.json", json.as_bytes().to_vec());
        resolver.insert_data("places/t/survey/geo.bin", bin);
        resolver
    }

    fn cook(nodes: &str) -> Result<Value, String> {
        let graph = Graph::from_json(&format!(r#"{{ "wurld": 1, "nodes": {nodes}, "output": "out" }}"#)).unwrap();
        let mut evaluator = Evaluator::new(Arc::new(crate::registry()), Arc::new(resolver()));
        evaluator.validate = true;
        evaluator
            .cook(&Arc::new(graph), &CookContext::default())
            .map(|cooked| cooked.value)
            .map_err(|e| e.to_string())
    }

    fn geometry(nodes: &str) -> Arc<Geometry> {
        match cook(nodes).unwrap() {
            Value::Geometry(geo) => geo,
            other => panic!("{}", other.summary()),
        }
    }

    #[test]
    fn terrain_blends_near_into_far_with_layers() {
        let Value::HeightField(terrain) = cook(
            r#"{ "out": { "type": "survey_terrain", "params": { "path": "places/t/survey", "span": 300, "cell": 5, "blend": 20 } } }"#,
        )
        .unwrap() else {
            panic!()
        };
        let terrain: Arc<HeightField> = terrain;
        assert_eq!((terrain.grid().nx, terrain.grid().size().x), (60, 300.0));
        let h = terrain.height();
        assert!(
            (h.linear(0.0, 0.0) - 15.0).abs() < 1.0,
            "the near grid in the middle: {}",
            h.linear(0.0, 0.0)
        );
        assert!(h.linear(20.0, 0.0) > h.linear(-20.0, 0.0) + 5.0);
        assert!((h.linear(120.0, 0.0) - 50.0).abs() < 0.01, "the far grid outside");
        assert_eq!(
            terrain.layers().map(|(n, _)| n).collect::<Vec<_>>(),
            ["canopy", "cover", "height"]
        );
        assert!((terrain.layer("canopy").unwrap().linear(-100.0, -100.0) - 5.0).abs() < 0.2);
        // Cover is a class: nearest, never blended.
        let cover = terrain.layer("cover").unwrap();
        assert!(cover.data().iter().all(|v| *v == 10.0 || *v == 30.0));
        assert_eq!((cover.linear(-50.0, -50.0), cover.linear(50.0, -50.0)), (10.0, 30.0));
    }

    #[test]
    fn features_filter_by_tag_shape_and_id() {
        let nodes = |params: &str| {
            format!(
                r#"{{ "out": {{ "type": "survey_features", "params": {{ "path": "places/t/survey", {params} }} }} }}"#
            )
        };
        let all = geometry(&nodes(r#""y": 2"#));
        assert_eq!((all.num_prims(), all.num_points()), (4, 3 + 4 + 3 + 3 + 1));
        assert_eq!(all.prim_kind(0), PrimKind::Polyline);
        assert!((1..4).all(|prim| all.prim_kind(prim) == PrimKind::Polygon && all.prim_area_normal(prim).y > 0.0));
        assert!(all.positions().iter().all(|p| p.y == 2.0));
        assert_eq!(
            all.prims().strings("tag_golf").unwrap().iter().collect::<Vec<_>>(),
            ["", "green", "bunker", ""]
        );
        assert_eq!(all.prims().strings("feature").unwrap().get(1), "8");
        assert_eq!(all.points().strings("tag_power").unwrap().get(13), "pole");
        assert_eq!(all.points().strings("feature").unwrap().get(13), "6561002298");

        let greens = geometry(&nodes(r#""where": "golf=green""#));
        assert_eq!((greens.num_prims(), greens.num_points()), (1, 4));
        assert_eq!(geometry(&nodes(r#""where": "golf=green|bunker""#)).num_prims(), 2);
        assert_eq!(geometry(&nodes(r#""where": "golf, !golf=green""#)).num_prims(), 1);
        assert_eq!(geometry(&nodes(r#""where": "id=7|11""#)).num_prims(), 2);
        assert_eq!(geometry(&nodes(r#""where": "name=Long Creek""#)).num_prims(), 1);
        assert_eq!(geometry(&nodes(r#""shape": "outlines""#)).num_prims(), 3);
        let lines = geometry(&nodes(r#""shape": "lines", "clip": 100"#));
        assert_eq!(
            (lines.num_prims(), lines.num_points()),
            (1, 2),
            "the far end of the creek is clipped"
        );
        let points = geometry(&nodes(r#""shape": "points""#));
        assert_eq!(
            (points.num_prims(), points.positions()),
            (0, &[Vec3::new(1.0, 0.0, 2.0)][..])
        );
    }

    #[test]
    fn trees_are_points_with_stable_ids() {
        let all = geometry(r#"{ "out": { "type": "survey_trees", "params": { "path": "places/t/survey" } } }"#);
        assert_eq!(all.positions(), [Vec3::new(5.0, 0.0, -7.0), Vec3::new(300.0, 0.0, 0.0)]);
        assert_eq!(all.points().get::<f32>("height").unwrap(), [18.0, 6.0]);
        assert_eq!(all.points().get::<f32>("crown").unwrap(), [4.5, 2.0]);
        let tall = geometry(
            r#"{ "out": { "type": "survey_trees", "params": { "path": "places/t/survey", "min_height": 10, "height_attribute": "tall" } } }"#,
        );
        assert_eq!(
            (tall.num_points(), tall.points().get::<f32>("tall").unwrap()[0]),
            (1, 18.0)
        );
        let near = geometry(
            r#"{ "out": { "type": "survey_trees", "params": { "path": "places/t/survey", "radius": 100 } } }"#,
        );
        assert_eq!(near.num_points(), 1);
        let far = geometry(
            r#"{ "all": { "type": "survey_trees", "params": { "path": "places/t/survey" } },
                 "out": { "type": "scatter_exclude", "inputs": { "points": "all", "shapes": "site" } },
                 "site": { "type": "curve", "params": { "points": "-50 -50, 50 -50, 50 50, -50 50", "closed": true } } }"#,
        );
        assert_eq!(far.points().get::<i32>("id").unwrap(), [1], "the id is the survey row");
    }

    #[test]
    fn a_missing_survey_names_the_file() {
        let error = cook(r#"{ "out": { "type": "survey_trees", "params": { "path": "places/none" } } }"#).unwrap_err();
        assert!(error.contains("places/none/geo.json"), "{error}");
    }
}
