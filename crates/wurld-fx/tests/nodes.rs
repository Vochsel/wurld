//! The effects nodes, cooked in small graphs. Every simulation is checked
//! for the rule that matters most: jumping to a frame gives exactly what
//! playing up to it gave.

use std::sync::Arc;
use wurld_core::{Geometry, Vec3, Volume};
use wurld_graph::{CookContext, Evaluator, Graph, MemoryResolver, Value};

fn graph(nodes: &str) -> Arc<Graph> {
    Arc::new(
        Graph::from_json(&format!(r#"{{ "wurld": 1, "nodes": {nodes}, "output": "out" }}"#))
            .unwrap_or_else(|e| panic!("{e}")),
    )
}

fn evaluator() -> Evaluator {
    let mut evaluator = Evaluator::new(Arc::new(wurld_nodes::registry()), Arc::new(MemoryResolver::new()));
    evaluator.validate = true;
    evaluator
}

fn cook(evaluator: &mut Evaluator, graph: &Arc<Graph>, frame: f64) -> Value {
    evaluator
        .cook(graph, &CookContext::at_frame(frame))
        .unwrap_or_else(|e| panic!("{e}"))
        .value
}

/// Cooks at `frame` in a fresh evaluator.
fn at(nodes: &str, frame: f64) -> Value {
    cook(&mut evaluator(), &graph(nodes), frame)
}

fn geometry(value: Value) -> Arc<Geometry> {
    match value {
        Value::Geometry(geometry) => geometry,
        other => panic!("expected geometry, got {}", other.summary()),
    }
}

fn volume(value: Value) -> Arc<Volume> {
    match value {
        Value::Volume(volume) => volume,
        other => panic!("expected a volume, got {}", other.summary()),
    }
}

/// Plays frames 0 to `frame` one after another in one evaluator, then
/// jumps straight to `frame` in another: the two must agree exactly.
fn jump_equals_play(nodes: &str, frame: u32) -> Value {
    let graph = graph(nodes);
    let mut player = evaluator();
    let mut played = None;
    for f in 0..=frame {
        played = Some(cook(&mut player, &graph, f as f64));
    }
    let jumped = cook(&mut evaluator(), &graph, frame as f64);
    assert!(
        played.as_ref() == Some(&jumped),
        "jumping to frame {frame} differs from playing to it"
    );
    // And going back to an earlier frame afterwards changes nothing.
    let earlier = cook(&mut player, &graph, (frame / 2) as f64);
    assert!(earlier == cook(&mut evaluator(), &graph, (frame / 2) as f64));
    jumped
}

const FOUNTAIN: &str = r#"{
    "nozzle": { "type": "emitter", "params": { "position": [0, 0.5, 0] } },
    "out": { "type": "particles", "inputs": { "emitter": "nozzle" }, "params": { "rate": 200, "speed": 6, "life": 1.5 } } }"#;

#[test]
fn particles_play_and_jump_alike() {
    let particles = geometry(jump_equals_play(FOUNTAIN, 30));
    assert!(particles.num_points() > 200);
    let b = particles.bounds();
    assert!(b.min.y >= 0.0 && b.max.y > 1.5 && b.max.y < 3.3, "{b:?}");
    // Before the start nothing has been simulated but the first step.
    assert!(geometry(at(FOUNTAIN, 0.0)).num_points() <= 9);
    // A negative start frame fills the fountain before the film begins.
    let rolled = FOUNTAIN.replace(r#""rate": 200"#, r#""rate": 200, "start_frame": -36"#);
    assert!(geometry(at(&rolled, 0.0)).num_points() > 250);
}

#[test]
fn sparks_fly_from_where_particles_strike_and_leave_trails() {
    let nodes = r#"{
        "nozzle": { "type": "emitter", "params": { "position": [0, 2, 0] } },
        "shot": { "type": "particles", "inputs": { "emitter": "nozzle" }, "params": { "rate": 60, "speed": 8, "direction": [1, -1, 0], "spread": 5, "on_hit": "die", "life": 4 } },
        "sparks": { "type": "particles", "inputs": { "emitter": "shot" }, "params": { "emit_from": "hit", "rate": 8, "speed": 3, "spread": 60, "life": 0.6, "inherit": 0.2, "size": 0.005 } },
        "out": { "type": "trails", "inputs": { "particles": "sparks" }, "params": { "length": 6 } } }"#;
    let trails = geometry(jump_equals_play(nodes, 24));
    assert!(trails.num_prims() > 20, "{} trails", trails.num_prims());
    assert!(trails.points().get::<f32>("width").is_some());
    // Sparks are born on the ground, downrange of the nozzle.
    let b = trails.bounds();
    assert!(b.min.x > 0.5 && b.min.y >= 0.0 && b.max.y < 1.0, "{b:?}");
    let streaks = nodes.replace(
        r#"{ "type": "trails", "inputs": { "particles": "sparks" }, "params": { "length": 6 } }"#,
        r#"{ "type": "streaks", "inputs": { "particles": "sparks" } }"#,
    );
    assert!(geometry(at(&streaks, 24.0)).num_prims() > 20);
}

#[test]
fn particles_collide_with_terrain_and_colliders() {
    let nodes = r#"{
        "tray": { "type": "grid", "params": { "size": [2, 0, 2], "centre": [0, 3, 0], "rows": 4, "columns": 4 } },
        "hill": { "type": "hf_create", "params": { "size": [20, 0, 20], "cell": 0.5, "height": 1 } },
        "rock": { "type": "box", "params": { "size": [1, 1, 1], "centre": [0, 1.5, 0] } },
        "out": { "type": "particles", "inputs": { "emitter": "tray", "ground": "hill", "collider": "rock" },
                 "params": { "rate": 300, "speed": 0, "life": 3, "on_hit": "stick", "size": 0.02, "size_variation": 0, "direction": [0, -1, 0] } } }"#;
    let particles = geometry(jump_equals_play(nodes, 40));
    let stuck = particles.points().get::<i32>("stuck").unwrap();
    assert!(stuck.iter().filter(|s| **s != 0).count() > 50);
    for (p, s) in particles.positions().iter().zip(stuck) {
        // Nothing is inside the rock or under the hill; what has stuck is on one of them.
        let in_rock = p.x.abs() < 0.49 && p.z.abs() < 0.49 && p.y > 1.01 && p.y < 1.99;
        assert!(!in_rock && p.y >= 1.0, "{p:?}");
        if *s != 0 {
            assert!(
                (p.y - 1.02).abs() < 1e-3
                    || (p.y - 2.02).abs() < 1e-3
                    || (p.x.abs() - 0.52).abs() < 1e-3
                    || (p.z.abs() - 0.52).abs() < 1e-3,
                "{p:?}"
            );
        }
    }
}

#[test]
fn smoke_rises_as_a_volume_with_a_skin() {
    let nodes =
        r#"{ "out": { "type": "smoke", "params": { "size": [2, 3, 2], "centre": [0, 1.5, 0], "voxel": 0.125 } } }"#;
    let smoke = volume(jump_equals_play(nodes, 30));
    assert_eq!(smoke.dims(), [16, 24, 16]);
    assert!(smoke.sample(Vec3::new(0.0, 0.4, 0.0)) > 0.2, "thick at the source");
    assert!(smoke.sample(Vec3::new(0.0, 1.0, 0.0)) > 0.01, "it has risen");
    assert!(smoke.data().iter().all(|d| d.is_finite() && *d >= 0.0));
    let heat = volume(at(
        &nodes.replace(r#""voxel": 0.125"#, r#""voxel": 0.125, "output": "temperature""#),
        30.0,
    ));
    assert!(heat.sample(Vec3::new(0.0, 0.3, 0.0)) > 0.3 && *heat.data() != *smoke.data());
    let skin = nodes.replace(r#""out": { "type": "smoke""#, r#""out": { "type": "volume_surface", "inputs": { "volume": "sim" }, "params": { "threshold": 0.05 } }, "sim": { "type": "smoke""#);
    let skin = geometry(at(&skin, 30.0));
    assert!(skin.num_prims() > 100 && skin.bounds().max.y > 1.0);
    // Points of a geometry are sources too.
    let two = r#"{ "at": { "type": "curve", "params": { "points": "-0.5 0.3 0, 0.5 0.3 0", "components": "xyz" } },
                   "out": { "type": "smoke", "inputs": { "source": "at" }, "params": { "size": [3, 2, 2], "centre": [0, 1, 0], "voxel": 0.125 } } }"#;
    let both = volume(at(two, 10.0));
    assert!(both.sample(Vec3::new(-0.5, 0.4, 0.0)) > 0.1 && both.sample(Vec3::new(0.5, 0.4, 0.0)) > 0.1);
    assert!(both.sample(Vec3::new(0.0, 0.3, 0.0)) < both.sample(Vec3::new(0.5, 0.4, 0.0)));
}

#[test]
fn a_wall_breaks_and_its_pieces_fall() {
    let nodes = r#"{
        "wall": { "type": "box", "params": { "size": [3, 2, 0.3], "centre": [0, 1, 0] } },
        "broken": { "type": "fracture", "inputs": { "in": "wall" }, "params": { "pieces": 16, "impact": [0, 1, 0], "focus": 0.5 } },
        "out": { "type": "debris", "inputs": { "pieces": "broken" }, "params": { "start_frame": 10, "blast": 6, "blast_origin": [0, 1, -1], "lift": 2 } } }"#;
    // Whole until the start frame.
    let before = geometry(at(nodes, 5.0));
    let b = before.bounds();
    assert!(
        (b.size() - Vec3::new(3.0, 2.0, 0.3)).abs().max_element() < 1e-3,
        "{b:?}"
    );
    let after = geometry(jump_equals_play(nodes, 50));
    assert_eq!(after.num_points(), before.num_points());
    let b = after.bounds();
    assert!(b.max.z > 1.0 && b.min.y > -0.05, "{b:?}");
    assert!(after.points().get::<Vec3>("v").is_some());
}

#[test]
fn birds_flock_and_any_frame_is_the_same_twice() {
    let nodes = r#"{ "out": { "type": "flock", "params": { "count": 30, "home": [0, 12, 0] } } }"#;
    let flock = geometry(jump_equals_play(nodes, 20));
    assert_eq!(flock.instances.len(), 30);
    let b = flock.bounds();
    assert!(b.min.y > 2.0 && b.size().x < 60.0, "{b:?}");
    // The default start frame is before the film, so frame 0 is already in flight.
    assert!(geometry(at(nodes, 0.0)).instances.len() == 30);
}

#[test]
fn rope_and_cloth_hang_from_their_pins() {
    let rope = r#"{
        "line": { "type": "line", "params": { "from": [0, 3, 0], "to": [4, 3, 0], "points": 24 } },
        "out": { "type": "rope", "inputs": { "curve": "line" }, "params": { "slack": 1.2, "start_frame": -40 } } }"#;
    let hung = geometry(jump_equals_play(rope, 12));
    let p = hung.positions();
    assert!(p[0].distance(Vec3::new(0.0, 3.0, 0.0)) < 1e-5 && p[23].distance(Vec3::new(4.0, 3.0, 0.0)) < 1e-5);
    let lowest = p.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    assert!(lowest < 2.2 && lowest > 0.5, "it sags to {lowest}");
    assert!(hung.points().get::<f32>("width").is_some());
    let flag = r#"{
        "sheet": { "type": "grid", "params": { "size": [1.5, 0, 1], "rows": 8, "columns": 12 } },
        "up": { "type": "transform", "inputs": { "in": "sheet" }, "params": { "rotate": [90, 0, 0], "translate": [0.75, 4, 0] } },
        "out": { "type": "cloth", "inputs": { "mesh": "up" }, "params": { "pin": "left", "wind": [6, 0, 1] } } }"#;
    let flying = geometry(jump_equals_play(flag, 24));
    let b = flying.bounds();
    assert!(b.min.x.abs() < 1e-4, "the hoist stays on the pole: {b:?}");
    assert!(b.size().z > 0.05, "it is out of its plane: {b:?}");
    assert!(b.max.x < 1.6 && b.min.y > 2.4);
}

#[test]
fn weather_water_and_projectiles_are_functions_of_time() {
    for (node, count) in [("rain", 3000), ("snow", 3000), ("dust", 1500)] {
        let nodes = format!(r#"{{ "out": {{ "type": "{node}" }} }}"#);
        let (a, b) = (geometry(at(&nodes, 12.0)), geometry(at(&nodes, 13.0)));
        assert!(a.num_points() >= count, "{node}: {}", a.num_points());
        assert!(a.positions() != b.positions(), "{node} moves");
        assert!(*a == *geometry(at(&nodes, 12.0)), "{node} is the same twice");
    }
    let pond = r#"{
        "water": { "type": "grid", "params": { "size": [6, 0, 6], "rows": 60, "columns": 60 } },
        "stone": { "type": "emitter" },
        "out": { "type": "ripples", "inputs": { "surface": "water", "drops": "stone" }, "params": { "amplitude": 0.05 } } }"#;
    let (still, ringing) = (geometry(at(pond, 0.0)), geometry(at(pond, 36.0)));
    assert!(still.bounds().size().y < 1e-6);
    let height = ringing.bounds().size().y;
    assert!(height > 0.01 && height < 0.1, "rings {height} m high");
    let spray = geometry(at(
        r#"{ "out": { "type": "splash", "params": { "position": [0, 0, 0] } } }"#,
        6.0,
    ));
    assert!(spray.num_points() > 100 && spray.bounds().max.y > 0.3);
    let shot = r#"{ "out": { "type": "projectile", "params": { "mode": "golf", "distance": 180, "start": [0, 0, 0], "bearing": 90 } } }"#;
    let (tee, flying, down) = (
        geometry(at(shot, 0.0)),
        geometry(at(shot, 60.0)),
        geometry(at(shot, 400.0)),
    );
    assert!(tee.positions()[0].length() < 0.03);
    assert!(flying.positions()[0].y > 15.0 && flying.positions()[0].x > 60.0);
    assert!((down.positions()[0].x - 180.0).abs() < 0.01 && down.positions()[0].y < 0.03);
    let path = geometry(at(
        &shot.replace(r#""bearing": 90"#, r#""bearing": 90, "output": "path""#),
        0.0,
    ));
    assert!(path.num_prims() == 1 && path.num_points() > 200 && path.bounds().max.y > 20.0);
    let thrown = r#"{ "ball": { "type": "sphere", "params": { "radius": 0.11 } },
        "out": { "type": "projectile", "inputs": { "geometry": "ball" }, "params": { "speed": 10, "elevation": 45, "radius": 0.11, "bearing": 0, "start": [0, 0.11, 0] } } }"#;
    let b = geometry(at(thrown, 17.0)).bounds();
    // Half way through a 10 m throw to the north: about 2.5 m up.
    assert!(
        (b.centre().z + 5.0).abs() < 0.3 && (b.centre().y - 2.6).abs() < 0.2,
        "{b:?}"
    );
}

#[test]
fn emitters_have_the_shape_asked_for() {
    for (shape, check) in [
        ("point", (|g: &Geometry| g.num_points() == 1) as fn(&Geometry) -> bool),
        ("ring", |g| {
            g.positions()
                .iter()
                .all(|p| ((*p - Vec3::Y).length() - 2.0).abs() < 1e-4 && (p.y - 1.0).abs() < 1e-6)
        }),
        ("disc", |g| {
            g.positions()
                .iter()
                .all(|p| (*p - Vec3::Y).length() <= 2.0 + 1e-4 && (p.y - 1.0).abs() < 1e-6)
        }),
        ("sphere", |g| {
            g.positions().iter().all(|p| (*p - Vec3::Y).length() <= 2.0 + 1e-4) && g.bounds().size().y > 2.5
        }),
        ("box", |g| {
            g.bounds().size().max_element() <= 1.0 && g.bounds().size().min_element() > 0.8
        }),
    ] {
        let nodes = format!(
            r#"{{ "out": {{ "type": "emitter", "params": {{ "shape": "{shape}", "position": [0, 1, 0], "radius": 2, "count": 200 }} }} }}"#
        );
        let g = geometry(at(&nodes, 0.0));
        assert!(check(&g), "{shape}");
        assert!(
            g.points()
                .get::<Vec3>("N")
                .unwrap()
                .iter()
                .all(|n| (n.length() - 1.0).abs() < 1e-3),
            "{shape}"
        );
    }
}
