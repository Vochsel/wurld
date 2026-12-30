use crate::testing::{cook, cook_error, cook_geometry};
use std::sync::Arc;
use wurld_core::{HeightField, PrimKind, Vec2, Vec3};
use wurld_graph::Value;

fn terrain(nodes: &str) -> Arc<HeightField> {
    match cook(nodes) {
        Value::HeightField(terrain) => terrain,
        other => panic!("expected a heightfield, got {}", other.summary()),
    }
}

/// A 200 m square of 2 m cells sloping up to the east, as the node `base`.
const SLOPE: &str = r#""flat": { "type": "hf_create", "params": { "size": [200, 0, 200], "cell": 2 } },
    "base": { "type": "hf_wrangle", "inputs": { "in": "flat" }, "params": { "code": "@height = 20 + @P.x * 0.1;" } }"#;

#[test]
fn create_places_the_grid() {
    let t = terrain(
        r#"{ "out": { "type": "hf_create", "params": { "size": [100, 0, 60], "cell": 2, "centre": [10, 0, 0], "height": 3 } } }"#,
    );
    let grid = t.grid();
    assert_eq!((grid.nx, grid.nz, grid.cell), (50, 30, 2.0));
    assert_eq!(grid.min, Vec2::new(-40.0, -30.0));
    assert_eq!(t.height().range(), Some((3.0, 3.0)));
    assert!(cook_error(r#"{ "out": { "type": "hf_create", "params": { "cell": 0 } } }"#).contains("above 0"));
    assert!(
        cook_error(r#"{ "out": { "type": "hf_create", "params": { "size": [90000, 0, 90000], "cell": 1 } } }"#)
            .contains("too many")
    );
}

#[test]
fn noise_kinds_modes_and_masks() {
    let nodes = |params: &str| {
        format!(
            r#"{{ {SLOPE}, "out": {{ "type": "hf_noise", "inputs": {{ "in": "base" }}, "params": {{ {params} }} }} }}"#
        )
    };
    for kind in ["fbm", "ridged", "billow", "worley", "value"] {
        let t = terrain(&nodes(&format!(
            r#""kind": "{kind}", "amplitude": 10, "frequency": 0.03, "mode": "set""#
        )));
        let (lo, hi) = t.height().range().unwrap();
        assert!(lo >= 0.0 && hi <= 10.0 && hi - lo > 3.0, "{kind}: {lo}..{hi}");
    }
    let plain = terrain(&nodes(r#""amplitude": 10, "frequency": 0.03, "seed": 1"#));
    assert_eq!(
        *plain,
        *terrain(&nodes(r#""amplitude": 10, "frequency": 0.03, "seed": 1"#))
    );
    assert_ne!(
        *plain,
        *terrain(&nodes(r#""amplitude": 10, "frequency": 0.03, "seed": 2"#))
    );
    assert_ne!(
        *plain,
        *terrain(&nodes(r#""amplitude": 10, "frequency": 0.03, "seed": 1, "warp": 40"#))
    );
    // Added to the slope, never below it.
    let base = terrain(&format!(
        r#"{{ {SLOPE}, "out": {{ "type": "null", "inputs": {{ "in": "base" }} }} }}"#
    ));
    assert!(
        plain
            .height()
            .data()
            .iter()
            .zip(base.height().data())
            .all(|(a, b)| a >= b)
    );
    let signed = terrain(&nodes(
        r#""amplitude": 10, "frequency": 0.03, "signed": true, "mode": "set""#,
    ));
    assert!(signed.height().range().unwrap().0 < -1.0);
    // A new layer, and a mask that confines the noise to the east.
    let masked = terrain(&format!(
        r#"{{ {SLOPE}, "m": {{ "type": "hf_wrangle", "inputs": {{ "in": "base" }}, "params": {{ "code": "@east = @P.x > 0;" }} }},
             "out": {{ "type": "hf_noise", "inputs": {{ "in": "m" }}, "params": {{ "layer": "rock", "amplitude": 1, "frequency": 0.05, "mask": "east" }} }} }}"#
    ));
    let rock = masked.layer("rock").unwrap();
    assert_eq!(rock.linear(-50.0, 0.0), 0.0);
    assert!(rock.range().unwrap().1 > 0.3);
    assert!(cook_error(&nodes(r#""mask": "nope""#)).contains("no layer `nope`; these exist: height"));
}

#[test]
fn combine_layer_and_remap() {
    let t = terrain(&format!(
        r#"{{ {SLOPE},
            "hill": {{ "type": "hf_create", "params": {{ "size": [400, 0, 400], "cell": 8, "height": 5 }} }},
            "sum": {{ "type": "hf_combine", "inputs": {{ "a": "base", "b": "hill" }}, "params": {{ "op": "add" }} }},
            "copy": {{ "type": "hf_layer", "inputs": {{ "in": "sum" }}, "params": {{ "op": "copy", "layer": "height", "to": "raw" }} }},
            "out": {{ "type": "hf_remap", "inputs": {{ "in": "copy" }}, "params": {{ "layer": "raw", "to": "high", "from_min": 20, "from_max": 30 }} }} }}"#
    ));
    assert!(
        (t.height().linear(0.0, 0.0) - 25.0).abs() < 0.2,
        "another grid is resampled and added"
    );
    assert_eq!(
        t.layers().map(|(n, _)| n).collect::<Vec<_>>(),
        ["height", "high", "raw"]
    );
    let high = t.layer("high").unwrap();
    assert_eq!((high.linear(-90.0, 0.0), high.linear(90.0, 0.0)), (0.0, 1.0));
    assert!((high.linear(0.0, 0.0) - 0.5).abs() < 0.02);

    let ops = |op: &str, rest: &str| {
        terrain(&format!(
            r#"{{ {SLOPE}, "five": {{ "type": "hf_layer", "inputs": {{ "in": "base" }}, "params": {{ "op": "fill", "layer": "five", "value": 5 }} }},
                 "out": {{ "type": "hf_layer", "inputs": {{ "in": "five" }}, "params": {{ "op": "{op}", "layer": "five" {rest} }} }} }}"#
        ))
    };
    assert_eq!(
        ops("rename", r#", "to": "six""#)
            .layers()
            .map(|(n, _)| n)
            .collect::<Vec<_>>(),
        ["height", "six"]
    );
    assert_eq!(ops("delete", "").layers().count(), 1);
    assert_eq!(ops("copy", r#", "to": "b""#).layer("b").unwrap().at(3, 3), 5.0);
    let blend = terrain(&format!(
        r#"{{ {SLOPE}, "hill": {{ "type": "hf_create", "params": {{ "size": [200, 0, 200], "cell": 2, "height": 100 }} }},
             "out": {{ "type": "hf_combine", "inputs": {{ "a": "base", "b": "hill" }}, "params": {{ "op": "blend", "amount": 0.25 }} }} }}"#
    ));
    assert!((blend.height().linear(0.0, 0.0) - 40.0).abs() < 0.1);
}

#[test]
fn wrangle_reads_and_writes_layers() {
    let t = terrain(&format!(
        r#"{{ {SLOPE}, "out": {{ "type": "hf_wrangle", "inputs": {{ "in": "base" }},
            "params": {{ "code": "@wet = smoothstep(22, 18, @height); @height -= @wet * 2; @row = @iz;" }} }} }}"#
    ));
    assert_eq!(t.layers().map(|(n, _)| n).collect::<Vec<_>>(), ["height", "row", "wet"]);
    assert_eq!(t.layer("wet").unwrap().linear(-80.0, 0.0), 1.0);
    assert!((t.height().linear(-80.0, 0.0) - 10.0).abs() < 0.2);
    assert!((t.height().linear(80.0, 0.0) - 28.0).abs() < 0.2);
    assert_eq!(t.layer("row").unwrap().at(5, 7), 7.0);
    let error = cook_error(&format!(
        r#"{{ {SLOPE}, "out": {{ "type": "hf_wrangle", "inputs": {{ "in": "base" }}, "params": {{ "code": "@kind = 'rock';" }} }} }}"#
    ));
    assert!(error.contains("@kind is not a number"), "{error}");
}

#[test]
fn blur_and_terrace() {
    let step = r#""flat": { "type": "hf_create", "params": { "size": [100, 0, 100], "cell": 1 } },
        "base": { "type": "hf_wrangle", "inputs": { "in": "flat" }, "params": { "code": "@height = @P.x > 0 ? 10 : 0;" } }"#;
    let t = terrain(&format!(
        r#"{{ {step}, "out": {{ "type": "hf_blur", "inputs": {{ "in": "base" }}, "params": {{ "radius": 5 }} }} }}"#
    ));
    let h = t.height();
    assert!(
        (h.linear(0.0, 0.0) - 5.0).abs() < 0.5,
        "the edge is halfway: {}",
        h.linear(0.0, 0.0)
    );
    assert!(h.linear(-30.0, 0.0).abs() < 1e-4 && (h.linear(30.0, 0.0) - 10.0).abs() < 1e-3);
    let ramp = h.linear(3.0, 0.0) - h.linear(-3.0, 0.0);
    assert!(ramp > 2.0 && ramp < 9.0, "soft edge: {ramp}");

    let t = terrain(&format!(
        r#"{{ {SLOPE}, "out": {{ "type": "hf_terrace", "inputs": {{ "in": "base" }}, "params": {{ "step": 4, "sharpness": 1 }} }} }}"#
    ));
    // The slope 10..30 m becomes flats at multiples of 4 m.
    let flats = t
        .height()
        .data()
        .iter()
        .filter(|h| ((*h / 4.0).round() * 4.0 - **h).abs() < 0.05)
        .count();
    assert!(flats as f32 > 0.8 * t.grid().len() as f32, "{flats} flat cells");
    let soft = terrain(&format!(
        r#"{{ {SLOPE}, "out": {{ "type": "hf_terrace", "inputs": {{ "in": "base" }}, "params": {{ "step": 4, "sharpness": 0 }} }} }}"#
    ));
    assert!(
        (soft.height().linear(33.0, 0.0) - 23.3).abs() < 0.01,
        "no sharpness leaves the slope"
    );
}

#[test]
fn slope_altitude_and_curvature_masks() {
    // A ridge along z: 45 degree sides, crest at x = 0.
    let ridge = r#""flat": { "type": "hf_create", "params": { "size": [200, 0, 200], "cell": 2 } },
        "base": { "type": "hf_wrangle", "inputs": { "in": "flat" }, "params": { "code": "@height = max(0, 40 - abs(@P.x));" } }"#;
    let t = terrain(&format!(
        r#"{{ {ridge},
            "s": {{ "type": "hf_mask_slope", "inputs": {{ "in": "base" }}, "params": {{ "from": 20, "to": 40 }} }},
            "a": {{ "type": "hf_mask_altitude", "inputs": {{ "in": "s" }}, "params": {{ "from": 10, "to": 30 }} }},
            "x": {{ "type": "hf_mask_curvature", "inputs": {{ "in": "a" }}, "params": {{ "kind": "convex", "radius": 6 }} }},
            "out": {{ "type": "hf_mask_curvature", "inputs": {{ "in": "x" }}, "params": {{ "kind": "concave", "radius": 6, "layer": "hollow" }} }} }}"#
    ));
    let read = |name: &str, x: f32| t.layer(name).unwrap().linear(x, 0.0);
    assert_eq!((read("slope", 20.0), read("slope", 80.0)), (1.0, 0.0));
    assert_eq!((read("altitude", 35.0), read("altitude", 0.0)), (0.0, 1.0));
    assert!((read("altitude", 20.0) - 0.5).abs() < 0.05);
    assert!(
        read("curvature", 0.0) > 0.9 && read("curvature", 20.0) < 0.05,
        "the crest is convex"
    );
    assert!(
        read("hollow", 40.0) > 0.9 && read("hollow", 0.0) == 0.0,
        "the foot is concave"
    );
}

#[test]
fn hydraulic_erosion_cuts_gullies_and_reports_flow() {
    let hills = r#""flat": { "type": "hf_create", "params": { "size": [256, 0, 256], "cell": 2 } },
        "base": { "type": "hf_noise", "inputs": { "in": "flat" }, "params": { "amplitude": 60, "frequency": 0.01, "octaves": 4, "seed": 3 } }"#;
    let nodes = |params: &str| {
        format!(
            r#"{{ {hills}, "out": {{ "type": "hf_erode", "inputs": {{ "in": "base" }}, "params": {{ {params} }} }} }}"#
        )
    };
    let before = terrain(&format!(
        r#"{{ {hills}, "out": {{ "type": "null", "inputs": {{ "in": "base" }} }} }}"#
    ));
    let after = terrain(&nodes(r#""droplets": 20000, "seed": 1"#));
    let (a, b) = (before.height().data(), after.height().data());
    let changed = a.iter().zip(b).filter(|(x, y)| (*x - *y).abs() > 0.02).count();
    assert!(changed > a.len() / 10, "{changed} cells changed");
    let worst = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
    assert!(worst < 15.0, "no spikes: {worst}");
    // Soil is moved, not made: the mean height barely changes (some leaves at the edges).
    let mean = |v: &[f32]| v.iter().map(|x| *x as f64).sum::<f64>() / v.len() as f64;
    assert!((mean(a) - mean(b)).abs() < 0.4, "{} vs {}", mean(a), mean(b));
    let flow = after.layer("flow").unwrap();
    let (lo, hi) = flow.range().unwrap();
    assert!(lo >= 0.0 && hi == 1.0);
    // Water gathers low down: busy cells lie lower than quiet ones.
    let (mut busy, mut quiet) = (Vec::new(), Vec::new());
    for (f, h) in flow.data().iter().zip(b) {
        if *f > 0.6 {
            busy.push(*h)
        } else if *f < 0.1 {
            quiet.push(*h)
        }
    }
    assert!(mean(&busy) < mean(&quiet) - 3.0, "{} vs {}", mean(&busy), mean(&quiet));
    assert!(after.layer("sediment").unwrap().range().unwrap().1 > 0.05);
    assert_eq!(*after, *terrain(&nodes(r#""droplets": 20000, "seed": 1"#)));
    // A mask of zero protects everything from being cut.
    let held = terrain(&format!(
        r#"{{ {hills}, "m": {{ "type": "hf_layer", "inputs": {{ "in": "base" }}, "params": {{ "op": "fill", "layer": "hold", "value": 0 }} }},
             "out": {{ "type": "hf_erode", "inputs": {{ "in": "m" }}, "params": {{ "droplets": 5000, "mask": "hold" }} }} }}"#
    ));
    assert!(held.height().data().iter().zip(a).all(|(x, y)| x >= y));
}

#[test]
fn thermal_erosion_rests_at_the_talus_angle() {
    let cliff = r#""flat": { "type": "hf_create", "params": { "size": [100, 0, 20], "cell": 1 } },
        "base": { "type": "hf_wrangle", "inputs": { "in": "flat" }, "params": { "code": "@height = @P.x > 0 ? 20 : 0;" } }"#;
    let t = terrain(&format!(
        r#"{{ {cliff}, "out": {{ "type": "hf_thermal", "inputs": {{ "in": "base" }}, "params": {{ "talus": 45, "iterations": 400 }} }} }}"#
    ));
    let h = t.height();
    let steepest = (0..99)
        .map(|i| (h.at(i + 1, 10) - h.at(i, 10)).abs())
        .fold(0.0, f32::max);
    assert!(steepest < 1.3, "one metre a cell is 45 degrees: {steepest}");
    let total: f32 = h.data().iter().sum();
    assert!((total - 20.0 * 50.0 * 20.0).abs() < 1.0, "material is conserved");
    assert!(
        t.layer("debris").unwrap().linear(-5.0, 0.0) > 1.0,
        "scree lies at the foot"
    );
}

#[test]
fn carve_cuts_streams_and_grades_roads() {
    // A stream running west down the slope, drawn from the low end.
    let stream = terrain(&format!(
        r#"{{ {SLOPE}, "line": {{ "type": "curve", "params": {{ "points": "-90 0, 90 0" }} }},
             "out": {{ "type": "hf_carve", "inputs": {{ "in": "base", "curves": "line" }},
                      "params": {{ "half_width": 3, "falloff": 5, "elevation": "downhill", "offset": -1, "depth": 0.5, "mode": "cut", "mask": "stream" }} }} }}"#
    ));
    let h = stream.height();
    for x in [-60.0, 0.0, 60.0] {
        let ground = 20.0 + x * 0.1;
        // The lowest ground about the line (0.36 m lower, 3.6 m west), sunk 1 m, plus 0.5 m of channel.
        assert!(
            (h.linear(x, 0.0) - (ground - 1.86)).abs() < 0.25,
            "bed at {x}: {}",
            h.linear(x, 0.0)
        );
        assert!((h.linear(x, 20.0) - ground).abs() < 0.11, "untouched beyond the bank");
        let bank = h.linear(x, 5.5);
        assert!(bank > ground - 1.7 && bank < ground, "the bank eases up: {bank}");
    }
    let mask = stream.layer("stream").unwrap();
    assert_eq!((mask.linear(0.0, 1.0), mask.linear(0.0, 20.0)), (1.0, 0.0));
    let bed: Vec<f32> = (-80..80).step_by(4).map(|x| h.linear(x as f32, 0.0)).collect();
    assert!(
        bed.windows(2).all(|w| w[1] >= w[0] - 1e-3),
        "the bed never climbs downstream"
    );

    // A road at the curve's own height across the slope, with a width attribute.
    let road = terrain(&format!(
        r#"{{ {SLOPE}, "line": {{ "type": "curve", "params": {{ "points": "-50 25 0, 50 25 0", "components": "xyz", "width": 8 }} }},
             "out": {{ "type": "hf_carve", "inputs": {{ "in": "base", "curves": "line" }}, "params": {{ "falloff": 6, "elevation": "curve" }} }} }}"#
    ));
    let h = road.height();
    assert!(
        (h.linear(-30.0, 0.0) - 25.0).abs() < 0.05,
        "filled where the ground is low"
    );
    assert!(
        (h.linear(30.0, 3.0) - 25.0).abs() < 0.05,
        "cut where it is high, across the whole width"
    );
    assert!((h.linear(0.0, 30.0) - 20.0).abs() < 0.11);

    // A path that follows the terrain only smooths it.
    let path = terrain(&format!(
        r#"{{ {SLOPE}, "line": {{ "type": "curve", "params": {{ "points": "-50 0, 50 0" }} }},
             "out": {{ "type": "hf_carve", "inputs": {{ "in": "base", "curves": "line" }}, "params": {{ "half_width": 1, "offset": 0.05 }} }} }}"#
    ));
    assert!((path.height().linear(10.0, 0.0) - 21.05).abs() < 0.08);
}

#[test]
fn flatten_levels_pads_inside_outlines() {
    let nodes = |params: &str| {
        format!(
            r#"{{ {SLOPE}, "pad": {{ "type": "curve", "params": {{ "points": "-20 -10, 20 -10, 20 10, -20 10", "closed": true, "y": 50 }} }},
                 "out": {{ "type": "hf_flatten", "inputs": {{ "in": "base", "shapes": "pad" }}, "params": {{ {params} }} }} }}"#
        )
    };
    let t = terrain(&nodes(r#""lift": 0.5, "falloff": 6, "mask": "green""#));
    let h = t.height();
    for (x, z) in [(-15.0, 0.0), (0.0, 5.0), (15.0, -5.0)] {
        assert!(
            (h.linear(x, z) - 20.5).abs() < 0.05,
            "level at {x}, {z}: {}",
            h.linear(x, z)
        );
    }
    assert!((h.linear(60.0, 0.0) - 26.0).abs() < 0.11, "untouched far away");
    let shoulder = h.linear(23.0, 0.0);
    assert!(shoulder > 20.5 && shoulder < 22.3, "eased into the slope: {shoulder}");
    let mask = t.layer("green").unwrap();
    assert_eq!((mask.linear(0.0, 0.0), mask.linear(40.0, 0.0)), (1.0, 0.0));
    for (params, want) in [
        (r#""level": "min""#, 18.0),
        (r#""level": "max""#, 22.0),
        (r#""level": "shape""#, 50.0),
        (r#""level": "value", "value": 7"#, 7.0),
        (r#""level": "centre""#, 20.0),
    ] {
        let got = terrain(&nodes(params)).height().linear(0.0, 0.0);
        assert!((got - want).abs() < 0.11, "{params}: {got}");
    }
}

#[test]
fn shape_masks_and_distance() {
    let shapes = r#""green": { "type": "curve", "params": { "points": "-20 -10, 20 -10, 20 10, -20 10", "closed": true } },
        "road": { "type": "curve", "params": { "points": "-90 50, 90 50", "width": 6 } },
        "both": { "type": "merge", "inputs": { "in": ["green", "road"] } }"#;
    let t = terrain(&format!(
        r#"{{ {SLOPE}, {shapes},
            "m": {{ "type": "hf_mask_shapes", "inputs": {{ "in": "base", "shapes": "both" }}, "params": {{ "layer": "made", "feather": 2 }} }},
            "cut": {{ "type": "hf_mask_shapes", "inputs": {{ "in": "m", "shapes": "road" }}, "params": {{ "layer": "made", "combine": "subtract", "feather": 0 }} }},
            "out": {{ "type": "hf_distance", "inputs": {{ "in": "cut", "shapes": "both" }}, "params": {{ "max_distance": 30 }} }} }}"#
    ));
    let made = t.layer("made").unwrap();
    assert_eq!((made.linear(0.0, 0.0), made.linear(0.0, 30.0)), (1.0, 0.0));
    assert!((made.linear(20.0, 0.0) - 0.5).abs() < 0.3, "the edge is soft");
    assert_eq!(made.linear(0.0, 50.0), 0.0, "the road was cut back out");
    let d = t.layer("distance").unwrap();
    assert!((d.at(50, 50) + 9.0).abs() < 1e-4, "negative inside: {}", d.at(50, 50));
    assert!((d.linear(0.0, 20.0) - 10.0).abs() < 0.5);
    assert!((d.linear(0.0, 45.0) - 5.0).abs() < 0.5, "to the road's centre line");
    assert_eq!(d.linear(0.0, -90.0), 30.0, "held at the maximum");
}

#[test]
fn mesh_has_a_vertex_per_cell_with_layers() {
    let geo = cook_geometry(&format!(
        r#"{{ {SLOPE}, "m": {{ "type": "hf_wrangle", "inputs": {{ "in": "base" }}, "params": {{ "code": "@east = @P.x > 0;" }} }},
             "out": {{ "type": "hf_mesh", "inputs": {{ "in": "m" }} }} }}"#
    ));
    assert_eq!((geo.num_points(), geo.num_prims()), (100 * 100, 99 * 99));
    let p = geo.positions();
    assert_eq!(p[0], Vec3::new(-99.0, 10.1, -99.0));
    assert_eq!(p[199], Vec3::new(99.0, 29.9, -97.0), "points are numbered row by row");
    assert!(
        (0..geo.num_prims())
            .step_by(97)
            .all(|prim| geo.prim_area_normal(prim).y > 0.0),
        "faces look up"
    );
    let n = geo.points().get::<Vec3>("N").unwrap()[5050];
    assert!(n.x < -0.09 && n.y > 0.99 && n.z == 0.0, "{n}");
    let east = geo.points().get::<f32>("east").unwrap();
    assert_eq!((east[0], east[99]), (0.0, 1.0));
    assert_eq!(geo.points().get::<Vec2>("uv").unwrap()[99], Vec2::new(1.0, 0.0));
    let coarse = cook_geometry(&format!(
        r#"{{ {SLOPE}, "out": {{ "type": "hf_mesh", "inputs": {{ "in": "base" }}, "params": {{ "step": 3, "layers": "" }} }} }}"#
    ));
    assert_eq!((coarse.num_points(), coarse.num_prims()), (34 * 34, 33 * 33));
}

#[test]
fn clipmap_is_fine_in_the_middle_and_watertight() {
    let hills = r#""flat": { "type": "hf_create", "params": { "size": [1026, 0, 1026], "cell": 2 } },
        "base": { "type": "hf_noise", "inputs": { "in": "flat" }, "params": { "amplitude": 80, "frequency": 0.004, "seed": 2 } }"#;
    let geo = cook_geometry(&format!(
        r#"{{ {hills}, "out": {{ "type": "hf_mesh", "inputs": {{ "in": "base" }},
            "params": {{ "lod": "clipmap", "centre": [40, 0, -60], "inner": 60, "levels": 4 }} }} }}"#
    ));
    let uniform = 512 * 512;
    assert!(
        geo.num_prims() < uniform / 8,
        "{} prims against {uniform}",
        geo.num_prims()
    );
    let p = geo.positions();
    // Every edge inside the mesh is shared by exactly two faces, in opposite
    // directions; the others lie on the outer boundary. So there are no cracks.
    let mut edges = std::collections::BTreeMap::new();
    let (mut smallest, mut largest) = (f32::MAX, 0.0f32);
    for prim in 0..geo.num_prims() {
        assert_eq!(geo.prim_kind(prim), PrimKind::Polygon);
        let points = geo.prim_points(prim);
        let normal = geo.prim_area_normal(prim);
        assert!(normal.y > 0.0, "prim {prim} faces down");
        let c = points.iter().map(|&i| p[i as usize]).sum::<Vec3>() / points.len() as f32;
        if (c.x - 40.0).abs() < 30.0 && (c.z + 60.0).abs() < 30.0 {
            smallest = smallest.min(normal.y);
        }
        largest = largest.max(normal.y);
        for (k, &a) in points.iter().enumerate() {
            let b = points[(k + 1) % points.len()];
            *edges.entry((a.min(b), a.max(b))).or_insert(0i32) += if a < b { 1 } else { -1 };
        }
    }
    let (lo, hi) = (
        p.iter().fold(Vec3::MAX, |m, q| m.min(*q)),
        p.iter().fold(Vec3::MIN, |m, q| m.max(*q)),
    );
    for ((a, b), balance) in edges {
        if balance != 0 {
            let on_rim = |q: Vec3| q.x == lo.x || q.x == hi.x || q.z == lo.z || q.z == hi.z;
            assert!(
                balance.abs() == 1 && on_rim(p[a as usize]) && on_rim(p[b as usize]),
                "open edge {a}-{b}"
            );
        }
    }
    // 2 m quads (area normal 8) at the centre; 16 m quads at the rim.
    assert!((smallest - 8.0).abs() < 0.01, "{smallest}");
    assert!((largest - 512.0).abs() < 0.01, "{largest}");
    assert!(hi.x - lo.x > 1000.0, "the mesh spans the grid");
}

#[test]
fn project_puts_points_on_the_ground() {
    let nodes = |params: &str| {
        format!(
            r#"{{ {SLOPE}, "m": {{ "type": "hf_wrangle", "inputs": {{ "in": "base" }}, "params": {{ "code": "@east = @P.x > 0;" }} }},
                 "pts": {{ "type": "curve", "params": {{ "points": "-50 3 0, 50 3 0", "components": "xyz" }} }},
                 "out": {{ "type": "hf_project", "inputs": {{ "points": "pts", "terrain": "m" }}, "params": {{ {params} }} }} }}"#
        )
    };
    let snapped = cook_geometry(&nodes(r#""normal": true, "layers": "east height""#));
    assert!((snapped.positions()[0].y - 15.0).abs() < 0.01 && (snapped.positions()[1].y - 25.0).abs() < 0.01);
    assert!(snapped.points().get::<Vec3>("N").unwrap()[0].x < -0.09);
    assert_eq!(snapped.points().get::<f32>("east").unwrap(), [0.0, 1.0]);
    assert!((snapped.points().get::<f32>("height").unwrap()[1] - 25.0).abs() < 0.01);
    let above = cook_geometry(&nodes(r#""mode": "offset", "offset": 1"#));
    assert!(
        (above.positions()[0].y - 19.0).abs() < 0.01,
        "3 m above the ground, plus 1"
    );
    assert_eq!(above.num_prims(), 1, "curves stay curves");
}

#[test]
fn drape_fills_outlines_and_ribbons_on_the_ground() {
    let geo = cook_geometry(&format!(
        r#"{{ {SLOPE},
             "o": {{ "type": "curve", "params": {{ "points": "0 0, 8 0, 8 2, 2 2, 2 8, 0 8", "closed": true }} }},
             "r": {{ "type": "curve", "params": {{ "points": "20 -10, 20 10" }} }},
             "both": {{ "type": "merge", "inputs": {{ "in": ["o", "r"] }} }},
             "out": {{ "type": "hf_drape", "inputs": {{ "shapes": "both", "terrain": "base" }}, "params": {{ "spacing": 0.5, "offset": 0.1, "half_width": 1.5 }} }} }}"#
    ));
    let mut area = 0.0;
    for prim in 0..geo.num_prims() {
        let n = geo.prim_area_normal(prim);
        assert!(n.y > 0.0, "every face looks up");
        area += n.y / 2.0;
    }
    // The concave outline covers 28 square metres, the ribbon 3 m by 20 m.
    assert!((area - 88.0).abs() < 0.5, "{area}");
    let inside = geo.points().get::<f32>("inside").unwrap();
    for (p, &d) in geo.positions().iter().zip(inside) {
        // The ground of SLOPE is 20 + 0.1 x.
        assert!((p.y - (20.0 + 0.1 * p.x + 0.1)).abs() < 1e-3, "{p:?}");
        assert!((0.0..=1.5 + 1e-4).contains(&d));
    }
}

#[test]
fn closed_outlines_clear_the_diagonal_under_their_interior() {
    // At the centre of the cell the bilinear height is 0.5, while the
    // shared diagonal of the two ground triangles is at 1.
    let patch = |offset: f32| {
        cook_geometry(&format!(
            r#"{{
                "flat": {{ "type": "hf_create", "params": {{ "size": [9, 0, 9], "cell": 1 }} }},
                "hill": {{ "type": "hf_wrangle", "inputs": {{ "in": "flat" }}, "params": {{ "code": "@height = max(0, 1 - abs(@P.x - @P.z));" }} }},
                "outline": {{ "type": "curve", "params": {{ "points": "0.25 0.25, 0.25 0.75, 0.75 0.75, 0.75 0.25", "closed": true }} }},
                "out": {{ "type": "hf_drape", "inputs": {{ "shapes": "outline", "terrain": "hill" }}, "params": {{ "spacing": 0.25, "offset": {offset} }} }}
            }}"#
        ))
    };
    let raised = patch(0.04);
    let flush = patch(0.0);
    assert_eq!(raised.vertex_points(), flush.vertex_points());
    assert!(
        flush
            .positions()
            .iter()
            .any(|p| (*p - Vec3::splat(0.5)).length() < 1e-5)
    );
    for i in 0..raised.num_prims() {
        let [a, b, c] = std::array::from_fn(|k| raised.positions()[raised.prim_points(i)[k] as usize]);
        for u in 0..=8 {
            for v in 0..=8 - u {
                let p = a + (b - a) * (u as f32 / 8.0) + (c - a) * (v as f32 / 8.0);
                assert!(p.y >= 1.0099 - (p.x - p.z).abs(), "ground breaks through at {p:?}");
            }
        }
    }
}

#[test]
fn paved_ribbons_clear_grid_peaks_and_diagonal_ridges() {
    use crate::curve::shapes::xz;

    for (formula, ridge) in [("abs(@P.x) + abs(@P.z)", false), ("abs(@P.x - @P.z)", true)] {
        let geo = cook_geometry(&format!(
            r#"{{
                "flat": {{ "type": "hf_create", "params": {{ "size": [9, 0, 9], "cell": 1 }} }},
                "hill": {{ "type": "hf_wrangle", "inputs": {{ "in": "flat" }}, "params": {{ "code": "@height = max(0, 1 - ({formula}));" }} }},
                "road": {{ "type": "curve", "params": {{ "points": "-2.25 -0.45, 2.25 0.45", "width": 1.7 }} }},
                "out": {{ "type": "hf_drape", "inputs": {{ "shapes": "road", "terrain": "hill" }}, "params": {{ "spacing": 1.5, "offset": 0.04 }} }}
            }}"#
        ));
        let width = xz(geo.positions()[0]).distance(xz(geo.positions()[2]));
        assert!((width - 1.7).abs() < 1e-5, "curve width spans the whole road");
        assert_eq!(geo.num_prims(), 12, "clearance keeps the existing topology");
        for i in 0..geo.num_prims() {
            let [a, b, c] = std::array::from_fn(|k| geo.positions()[geo.prim_points(i)[k] as usize]);
            for u in 0..=16 {
                for v in 0..=16 - u {
                    let p = a + (b - a) * (u as f32 / 16.0) + (c - a) * (v as f32 / 16.0);
                    // The six ground triangles at the isolated peak form a hexagonal pyramid.
                    let diagonal = (p.x - p.z).abs();
                    let d = if ridge {
                        diagonal
                    } else {
                        diagonal.max(p.x.abs()).max(p.z.abs())
                    };
                    let ground = (1.0 - d).max(0.0);
                    assert!(p.y >= ground + 0.0099, "road at {p:?} clips into {ground}");
                }
            }
        }
    }
}
