//! The animation nodes, cooked in small graphs.

use std::sync::Arc;
use wurld_core::{Aabb, Geometry, Scene, Vec3};
use wurld_graph::Value;
use wurld_nodes::testing::{cook_error, cook_geometry, try_cook_at};

const FPS: f64 = 24.0;

fn cook_at(nodes: &str, seconds: f64) -> Value {
    try_cook_at(nodes, seconds * FPS).unwrap_or_else(|e| panic!("{e}"))
}

fn geometry_at(nodes: &str, seconds: f64) -> Arc<Geometry> {
    match cook_at(nodes, seconds) {
        Value::Geometry(geometry) => geometry,
        other => panic!("expected geometry, got {}", other.summary()),
    }
}

fn scene_at(nodes: &str, seconds: f64) -> Arc<Scene> {
    match cook_at(nodes, seconds) {
        Value::Scene(scene) => scene,
        other => panic!("expected a scene, got {}", other.summary()),
    }
}

/// A mannequin with a walk, ready for a node that needs a figure.
const FIGURE: &str = r#"
    "bones": { "type": "skeleton_humanoid" },
    "body": { "type": "mannequin", "inputs": { "skeleton": "bones" } },
    "walk": { "type": "clip_procedural", "inputs": { "skeleton": "bones" } },
    "idle": { "type": "clip_procedural", "inputs": { "skeleton": "bones" }, "params": { "kind": "idle" } },
"#;

fn graph(rest: &str) -> String {
    format!("{{ {FIGURE} {rest} }}")
}

fn level(b: &Aabb) -> Vec3 {
    b.centre() * Vec3::new(1.0, 0.0, 1.0)
}

#[test]
fn a_mannequin_stands_on_the_floor_at_its_height() {
    let geo = cook_geometry(&graph(
        r#""out": { "type": "skin", "inputs": { "geometry": "body", "skeleton": "bones" } }"#,
    ));
    let b = geo.bounds();
    assert!(b.min.y.abs() < 0.03 && (b.max.y - 1.75).abs() < 0.1, "{b:?}");
    let bones = cook_geometry(
        r#"{ "bones": { "type": "skeleton_humanoid" }, "out": { "type": "skeleton_geometry", "inputs": { "skeleton": "bones" } } }"#,
    );
    assert!(bones.num_points() >= 22);
}

#[test]
fn skin_follows_the_film_and_any_frame_cooks_alone() {
    let nodes =
        graph(r#""out": { "type": "skin", "inputs": { "geometry": "body", "skeleton": "bones", "clip": "walk" } }"#);
    let (a, b) = (geometry_at(&nodes, 0.0), geometry_at(&nodes, 1.0));
    assert_ne!(a.positions(), b.positions());
    // The walk carries the figure forward (+Z) at about its speed.
    let moved = b.bounds().centre().z - a.bounds().centre().z;
    assert!((1.0..1.8).contains(&moved), "moved {moved} m in a second");
    // Jumping to a frame gives what playing to it gave.
    assert_eq!(geometry_at(&nodes, 1.0).positions(), b.positions());
    // A set time holds the moment.
    let held = graph(
        r#""out": { "type": "skin", "inputs": { "geometry": "body", "skeleton": "bones", "clip": "walk" }, "params": { "time": 1 } }"#,
    );
    assert_eq!(geometry_at(&held, 0.0).positions(), b.positions());
    assert_eq!(geometry_at(&held, 3.0).positions(), b.positions());
}

#[test]
fn library_characters_take_recorded_and_procedural_clips() {
    let nodes = r#"{
        "bones": { "type": "skeleton_load", "params": { "id": "rocketbox/female-adult-02" } },
        "body": { "type": "character_load", "params": { "id": "rocketbox/female-adult-02", "lod": 1 } },
        "walk": { "type": "clip_load", "params": { "id": "rocketbox/female/walk" } },
        "out": { "type": "skin", "inputs": { "geometry": "body", "skeleton": "bones", "clip": "walk" }, "params": { "method": "dual_quaternion" } }
    }"#;
    let geo = geometry_at(nodes, 0.4);
    let b = geo.bounds();
    assert!(
        b.min.y > -0.06 && b.min.y < 0.08 && (1.5..1.9).contains(&b.max.y),
        "{b:?}"
    );
    assert!(geo.points().get::<Vec3>("Cd").is_some());
    let golf = r#"{
        "bones": { "type": "skeleton_load", "params": { "id": "rocketbox/male-adult-01" } },
        "body": { "type": "character_load", "params": { "id": "rocketbox/male-adult-01", "lod": 2 } },
        "swing": { "type": "clip_load", "params": { "id": "cmu/golf/drive" } },
        "out": { "type": "skin", "inputs": { "geometry": "body", "skeleton": "bones", "clip": "swing" } }
    }"#;
    let (address, top) = (geometry_at(golf, 0.0), geometry_at(golf, 2.3));
    assert!(address.bounds().min.y.abs() < 0.1);
    assert_ne!(address.positions(), top.positions());
    assert!(
        cook_error(r#"{ "out": { "type": "character_load", "params": { "id": "nobody/at-all" } } }"#)
            .contains("nobody/at-all")
    );
}

#[test]
fn clip_nodes_make_clips_that_still_drive_a_figure() {
    for (kind, node) in [
        (
            "blend",
            r#"{ "type": "clip_blend", "inputs": { "a": "walk", "b": "run", "skeleton": "bones" }, "params": { "weight": 0.5 } }"#,
        ),
        (
            "layer",
            r#"{ "type": "clip_layer", "inputs": { "base": "walk", "layer": "idle", "skeleton": "bones" }, "params": { "joints": "spine neck head" } }"#,
        ),
        (
            "retime",
            r#"{ "type": "clip_retime", "inputs": { "clip": "walk", "skeleton": "bones" }, "params": { "speed": 2 } }"#,
        ),
        (
            "in_place",
            r#"{ "type": "clip_in_place", "inputs": { "clip": "walk", "skeleton": "bones" } }"#,
        ),
        (
            "look_at",
            r#"{ "type": "clip_look_at", "inputs": { "clip": "walk", "skeleton": "bones" }, "params": { "target": [3, 1.6, 2] } }"#,
        ),
        (
            "ik",
            r#"{ "type": "clip_ik", "inputs": { "clip": "idle", "skeleton": "bones" }, "params": { "joint": "r_hand", "target": [-0.3, 1.2, 0.4] } }"#,
        ),
        (
            "foot_plant",
            r#"{ "type": "clip_foot_plant", "inputs": { "clip": "idle", "skeleton": "bones" } }"#,
        ),
        (
            "retarget",
            r#"{ "type": "clip_retarget", "inputs": { "clip": "walk", "source": "bones", "target": "bones" } }"#,
        ),
    ] {
        let nodes = graph(&format!(
            r#""run": {{ "type": "clip_procedural", "inputs": {{ "skeleton": "bones" }}, "params": {{ "kind": "run" }} }},
               "made": {node},
               "out": {{ "type": "skin", "inputs": {{ "geometry": "body", "skeleton": "bones", "clip": "made" }} }}"#
        ));
        let geo = try_cook_at(&nodes, 12.0).unwrap_or_else(|e| panic!("{kind}: {e}"));
        let Value::Geometry(geo) = geo else {
            panic!("{kind}: not geometry")
        };
        let b = geo.bounds();
        assert!(b.min.y > -0.15 && b.max.y > 1.4 && b.max.y < 2.0, "{kind}: {b:?}");
    }
}

#[test]
fn the_hand_reaches_its_target_and_things_ride_in_it() {
    let nodes = graph(
        r#""reach": { "type": "clip_ik", "inputs": { "clip": "idle", "skeleton": "bones" }, "params": { "joint": "r_hand", "target": [-0.35, 1.25, 0.35] } },
           "ball": { "type": "sphere", "params": { "radius": 0.03 } },
           "out": { "type": "joint_attach", "inputs": { "geometry": "ball", "skeleton": "bones", "clip": "reach" }, "params": { "joint": "r_hand" } }"#,
    );
    let ball = geometry_at(&nodes, 0.5);
    assert!(
        ball.bounds().centre().distance(Vec3::new(-0.35, 1.25, 0.35)) < 0.05,
        "{:?}",
        ball.bounds().centre()
    );
}

#[test]
fn a_walker_follows_its_path_over_the_ground() {
    let nodes = graph(
        r#""path": { "type": "curve", "params": { "points": "0 0, 0 20, 20 20" } },
           "hill": { "type": "hf_create", "params": { "size": [80, 0, 80], "cell": 1, "height": 5 } },
           "out": { "type": "character_on_path", "inputs": { "geometry": "body", "skeleton": "bones", "clip": "walk", "path": "path", "ground": "hill", "idle": "idle" } }"#,
    );
    let start = geometry_at(&nodes, 0.0).bounds();
    assert!(
        level(&start).length() < 0.6 && (start.min.y - 5.0).abs() < 0.08,
        "{start:?}"
    );
    let later = geometry_at(&nodes, 5.0);
    let b = later.bounds();
    // About 1.4 m/s along +Z, standing on the hill.
    assert!((5.0..9.0).contains(&b.centre().z) && b.centre().x.abs() < 0.5, "{b:?}");
    assert!((b.min.y - 5.0).abs() < 0.08, "feet at {}", b.min.y);
    // Round the corner it walks along +X.
    let heading = geometry_at(&nodes, 20.0);
    let h = heading
        .attribs(wurld_core::AttribClass::Detail)
        .get::<Vec3>("heading")
        .unwrap()[0];
    assert!(h.x > 0.9, "heading {h:?}");
    // At the end it stops and stands.
    let (end, after) = (geometry_at(&nodes, 60.0), geometry_at(&nodes, 61.0));
    assert!(level(&end.bounds()).distance(Vec3::new(20.0, 0.0, 20.0)) < 0.6);
    assert!(level(&end.bounds()).distance(level(&after.bounds())) < 0.05);
    assert_eq!(geometry_at(&nodes, 5.0).positions(), later.positions());
}

#[test]
fn follow_path_and_transform_keys_move_things() {
    let nodes = r#"{
        "boat": { "type": "box", "params": { "size": [1, 0.5, 3] } },
        "path": { "type": "curve", "params": { "points": "0 0, 30 0" } },
        "out": { "type": "follow_path", "inputs": { "geometry": "boat", "path": "path" }, "params": { "speed": 3 } }
    }"#;
    let b = geometry_at(nodes, 4.0).bounds();
    assert!((b.centre().x - 12.0).abs() < 0.01, "{b:?}");
    // Its long axis has turned to the direction of travel.
    assert!(b.size().x > 2.9 && b.size().z < 1.1, "{b:?}");
    let lift = r#"{
        "door": { "type": "box" },
        "out": { "type": "transform_keys", "inputs": { "geometry": "door" }, "params": { "translate": "0:0,0,0 2:0,3,0", "ease": "linear", "rotate": "0:0,0,0 2:0,90,0" } }
    }"#;
    assert!((geometry_at(lift, 1.0).bounds().centre().y - 1.5).abs() < 1e-3);
    assert!((geometry_at(lift, 9.0).bounds().centre().y - 3.0).abs() < 1e-3);
    assert!(cook_error(r#"{ "door": { "type": "box" }, "out": { "type": "transform_keys", "inputs": { "geometry": "door" }, "params": { "translate": "nonsense" } } }"#).contains("translate"));
}

#[test]
fn sway_moves_what_flexes_and_leaves_the_rest() {
    let nodes = r#"{
        "grass": { "type": "grass_tuft" },
        "out": { "type": "sway", "inputs": { "geometry": "grass" }, "params": { "strength": 0.2 } }
    }"#;
    let still = cook_geometry(r#"{ "out": { "type": "grass_tuft" } }"#);
    let (a, b) = (geometry_at(nodes, 1.0), geometry_at(nodes, 2.0));
    let flex = still.points().get::<f32>("flex").expect("grass carries flex");
    let mut moved = 0;
    #[allow(clippy::needless_range_loop)]
    for i in 0..still.num_points() {
        let shift = a.positions()[i].distance(still.positions()[i]);
        if flex[i] == 0.0 {
            assert_eq!(shift, 0.0);
        }
        assert!(
            shift <= 0.2 * flex[i] * 2.0 + 1e-4,
            "moved {shift} with flex {}",
            flex[i]
        );
        moved += usize::from(shift > 1e-3);
    }
    assert!(moved > still.num_points() / 4);
    assert_ne!(a.positions(), b.positions());
}

#[test]
fn a_crowd_walks_its_paths() {
    let nodes = graph(
        r#""paths": { "type": "curve", "params": { "points": "0 0, 0 30; 6 0, 6 30" } },
           "out": { "type": "crowd", "inputs": { "characters": ["body"], "skeleton": "bones", "clips": ["walk", "idle"], "paths": "paths" }, "params": { "count": 20, "poses": 8 } }"#,
    );
    let (a, b) = (geometry_at(&nodes, 0.0), geometry_at(&nodes, 2.0));
    assert_eq!(a.instances.len(), 20);
    assert!(a.instances.prototypes().len() <= 16);
    assert_ne!(a.instances.transforms(), b.instances.transforms());
    assert_eq!(
        geometry_at(&nodes, 2.0).instances.transforms(),
        b.instances.transforms()
    );
    let bounds = a.bounds();
    assert!(
        bounds.min.x > -3.5 && bounds.max.x < 9.5 && bounds.min.y.abs() < 0.1,
        "{bounds:?}"
    );
}

#[test]
fn cameras_frame_follow_and_ride() {
    let stage = graph(
        r#""path": { "type": "curve", "params": { "points": "0 0, 0 40" } },
           "walker": { "type": "character_on_path", "inputs": { "geometry": "body", "skeleton": "bones", "clip": "walk", "path": "path" } },
           "hero": { "type": "subject", "inputs": { "in": "walker" }, "params": { "name": "hero" } },
           "floor": { "type": "grid", "params": { "size": [100, 0, 100] } },
           "scene": { "type": "scene_output", "inputs": { "geometry": ["floor", "hero"] } },"#,
    );
    let stage = stage.trim_end().trim_end_matches('}');
    let shot = |node: &str, seconds: f64| {
        let scene = scene_at(&format!("{stage} \"out\": {node} }}"), seconds);
        let camera = scene.camera("main").expect("a main camera").clone();
        (scene, camera)
    };
    // A close-up stands nearer than a wide shot, and both look at the walker.
    let (_, wide) = shot(
        r#"{ "type": "camera_frame", "inputs": { "scene": "scene" }, "params": { "subject_name": "hero", "size": "wide" } }"#,
        0.0,
    );
    let (scene, close) = shot(
        r#"{ "type": "camera_frame", "inputs": { "scene": "scene" }, "params": { "subject_name": "hero", "size": "close_up", "thirds": 1 } }"#,
        0.0,
    );
    assert_eq!(scene.cameras.iter().filter(|c| c.name == "main").count(), 1);
    assert!(close.position.distance(close.target) < 0.5 * wide.position.distance(wide.target));
    assert!(wide.position.z > 3.0 && wide.target.y > 0.5 && wide.target.y < 1.5);
    assert!(close.target.y > 1.4);
    let head = wurld_anim::framing::project(&close, 16.0 / 9.0, Vec3::new(0.0, 1.6, 0.0)).unwrap();
    assert!((head.0 - 1.0 / 3.0).abs() < 0.12, "the head sits at {head:?}");
    // Following: the camera stays behind the walker as they go.
    let follow = r#"{ "type": "camera_follow", "inputs": { "scene": "scene", "subject": "walker" }, "params": { "distance": 4 } }"#;
    let ((_, a), (_, b)) = (shot(follow, 1.0), shot(follow, 6.0));
    assert!(b.position.z - a.position.z > 5.0);
    assert!(a.position.z < a.target.z && (a.target.z - a.position.z - 4.0).abs() < 0.3);
    // A dolly pushes in over its duration and then holds.
    let dolly = r#"{ "type": "camera_dolly", "inputs": { "scene": "scene" }, "params": { "subject_name": "hero", "size": "wide", "to_size": "close_up", "duration": 4, "time": "=min($T, 4)" } }"#;
    let ((_, d0), (_, d2), (_, d4)) = (shot(dolly, 0.0), shot(dolly, 2.0), shot(dolly, 4.0));
    let reach = |c: &wurld_core::Camera| c.position.distance(c.target);
    assert!(reach(&d0) > reach(&d2) && reach(&d2) > reach(&d4));
    // A crane rises.
    let crane = r#"{ "type": "camera_crane", "inputs": { "scene": "scene" }, "params": { "subject_name": "hero", "height": 1, "to_height": 9, "duration": 5 } }"#;
    assert!(shot(crane, 5.0).1.position.y - shot(crane, 0.0).1.position.y > 7.5);
    // A rail rides its curve and records the route.
    let rail = r#"{ "type": "camera_rail", "inputs": { "scene": "scene", "path": "rail" }, "params": { "subject_name": "hero", "duration": 10, "height": 1.5, "ease": "linear" } }"#;
    let rail_stage = format!(
        "{stage} \"rail\": {{ \"type\": \"curve\", \"params\": {{ \"points\": \"-10 5, 0 8, 10 5\" }} }}, \"out\": {rail} }}"
    );
    let (start, middle) = (scene_at(&rail_stage, 0.0), scene_at(&rail_stage, 5.0));
    let (c0, c5) = (start.camera("main").unwrap(), middle.camera("main").unwrap());
    assert!(
        c0.position.distance(Vec3::new(-10.0, 1.5, 5.0)) < 0.01 && c5.position.distance(Vec3::new(0.0, 1.5, 8.0)) < 0.3,
        "{:?}",
        c5.position
    );
    let route = middle.route("main").expect("the rail records a route");
    assert_eq!(route.keys.len(), 13);
    assert!((route.duration() - 10.0).abs() < 1e-3);
    // Hand-held: moves a little, the same every time.
    let held = format!(
        "{stage} \"framed\": {{ \"type\": \"camera_frame\", \"inputs\": {{ \"scene\": \"scene\" }} }}, \"out\": {{ \"type\": \"camera_handheld\", \"inputs\": {{ \"scene\": \"framed\" }}, \"params\": {{ \"amount\": 0.05 }} }} }}"
    );
    let (h1, h2) = (scene_at(&held, 1.0), scene_at(&held, 2.0));
    let (k1, k2) = (h1.camera("main").unwrap(), h2.camera("main").unwrap());
    let drift = k1.position.distance(k2.position);
    assert!(drift > 1e-4 && drift < 0.3, "drift {drift}");
    assert_eq!(scene_at(&held, 2.0).camera("main").unwrap(), k2);
}
