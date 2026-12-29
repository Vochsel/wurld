//! The session API against the real library: open a place, edit it, cook it,
//! play its story and draw it.

use serde_json::Value as Json;
use std::path::{Path, PathBuf};
use wurld_web::Engine;

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library")
}

fn files(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// An engine holding every asset, place and data file of the library.
fn engine() -> Engine {
    let mut engine = Engine::new();
    let root = library();
    let mut all = Vec::new();
    files(&root, &mut all);
    all.sort();
    for path in all {
        let relative = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let is_json = relative.ends_with(".json");
        if relative.starts_with("assets/") && is_json {
            engine.add_asset(&std::fs::read_to_string(&path).unwrap()).unwrap();
        } else if relative.ends_with("/place.json") {
            engine.add_place(&std::fs::read_to_string(&path).unwrap()).unwrap();
        } else if !relative.ends_with(".story.json") {
            engine.add_data(&relative, std::fs::read(&path).unwrap());
        }
    }
    engine
}

fn parse(text: String) -> Json {
    serde_json::from_str(&text).unwrap()
}

#[test]
fn opens_edits_and_cooks_a_place() {
    let mut engine = engine();
    let place = std::fs::read_to_string(library().join("places/pebble-flat/place.json")).unwrap();
    let opened = parse(engine.set_graph(&place));
    assert_eq!(
        (opened["ok"].as_bool(), opened["kind"].as_str()),
        (Some(true), Some("place"))
    );
    assert!(opened["params"].as_array().unwrap().iter().any(|p| p["name"] == "hour"));
    assert_eq!(parse(engine.check(0.0, 0))["ok"], true);

    let cooked = parse(engine.cook_open(0.0, 24.0, 0, ""));
    assert_eq!(cooked["ok"], true, "{cooked}");
    assert_eq!(cooked["type"], "scene");
    assert!(cooked["stats"]["nodes"].as_array().unwrap().len() > 3);
    let scene = &cooked["scene"];
    assert!(scene["instances"].as_u64().unwrap() > 10, "{scene}");
    assert!(scene["bounds"]["max"][0].as_f64().unwrap() > 1.0);
    assert_eq!(scene["cameras"][0]["name"], "main");
    let (_, version) = engine.scene().unwrap();

    // Cooking again is all cache.
    let again = parse(engine.cook_open(0.0, 24.0, 0, ""));
    assert_eq!(again["stats"]["nodes"].as_array().unwrap().len(), 0, "{again}");

    // An override of a place parameter changes the result.
    let before = scene["instances"].as_u64().unwrap();
    engine.set_override("stones", "12").unwrap();
    let fewer = parse(engine.cook_open(0.0, 24.0, 0, ""));
    assert!(fewer["scene"]["instances"].as_u64().unwrap() < before);
    assert!(engine.scene().unwrap().1 > version);
    engine.set_override("stones", "null").unwrap();

    // A node parameter with an error names the node and the parameter.
    let graph: Json = serde_json::from_str(&engine.graph_json().unwrap()).unwrap();
    let (name, _) = graph["nodes"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, node)| node["type"] == "scatter")
        .expect("the place scatters");
    engine.set_param(name, "count", "\"=nonsense(\"").unwrap();
    let failed = parse(engine.cook_open(0.0, 24.0, 0, ""));
    assert_eq!(failed["ok"], false);
    assert_eq!(
        (failed["error"]["top"].as_str(), failed["error"]["param"].as_str()),
        (Some(name.as_str()), Some("count"))
    );
    assert!(failed["error"]["text"].as_str().unwrap().contains(name.as_str()));
    engine.set_param(name, "count", "40").unwrap();
    let fixed = parse(engine.cook_open(0.0, 24.0, 0, ""));
    assert_eq!(fixed["ok"], true, "{fixed}");

    // Any node can be cooked and shown on its own.
    let node = parse(engine.cook_open(0.0, 24.0, 0, name));
    assert_eq!(
        (node["ok"].as_bool(), node["type"].as_str()),
        (Some(true), Some("geometry"))
    );
    assert!(parse(engine.cook_open(0.0, 24.0, 0, "no-such-node"))["error"]["text"].is_string());

    // Structural errors come back as data too.
    assert_eq!(parse(engine.update_graph("{ nonsense"))["ok"], false);
    assert!(engine.set_param("no-such-node", "x", "1").is_err());
    assert!(engine.export_obj().is_ok());
}

#[test]
fn asset_schemas_and_previews() {
    let mut engine = engine();
    let schema = parse(engine.asset_schema("rock/boulder").unwrap());
    assert_eq!(schema["name"], "asset:rock/boulder");
    assert!(schema["params"].as_array().unwrap().iter().any(|p| p["name"] == "seed"));
    assert!(schema["meta"]["description"].as_str().unwrap().len() > 10);
    assert!(engine.asset_schema("rock/none").is_err());

    // An asset on its own is shown under a default sky, framed.
    let asset = std::fs::read_to_string(library().join("assets/rock/boulder.json")).unwrap();
    assert_eq!(parse(engine.set_graph(&asset))["kind"], "asset");
    let cooked = parse(engine.cook_open(0.0, 24.0, 0, ""));
    assert_eq!(cooked["type"], "geometry", "{cooked}");
    let framing = &cooked["scene"]["framing"];
    assert!(framing["position"][1].as_f64().unwrap() > 0.0 && framing["fov"].as_f64().unwrap() > 10.0);

    // A material is shown on a ball.
    let material = r#"{ "wurld": 1, "output": "m", "nodes": { "m": { "type": "material", "params": { "name": "test/red", "base_color": [1, 0, 0] } } } }"#;
    assert_eq!(parse(engine.set_graph(material))["ok"], true);
    let cooked = parse(engine.cook_open(0.0, 24.0, 0, ""));
    assert_eq!(cooked["type"], "material", "{cooked}");
    assert!(cooked["scene"]["polygons"].as_u64().unwrap() > 1000);
}

#[test]
fn plays_a_story() {
    let mut engine = engine();
    let story = std::fs::read_to_string(library().join("places/pebble-flat/morning.story.json")).unwrap();
    let info = parse(engine.load_story(&story));
    assert_eq!(info["ok"], true, "{info}");
    let shots = info["shots"].as_array().unwrap();
    assert!(shots.len() >= 2 && info["duration"].as_f64().unwrap() > 1.0);
    assert_eq!(shots[1]["start"], shots[0]["duration"]);

    let first = parse(engine.story_frame(1.5));
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["shot"]["id"], shots[0]["id"]);
    assert!(first["camera"]["position"].is_array());
    let later = parse(engine.story_frame(shots[1]["start"].as_f64().unwrap() + 0.1));
    assert_eq!(later["shot"]["id"], shots[1]["id"]);
    assert_ne!(first["camera"]["position"], later["camera"]["position"]);
    assert_eq!(parse(engine.story_frame(1e6))["ok"], false);
    engine.close_story();
    assert_eq!(parse(engine.story_frame(0.0))["ok"], false);
}

/// The CPU path tracer a tile at a time, as a browser without WebGPU runs it: alone, and
/// shared between two workers. Either way the frame is the one-call render, byte for byte.
#[test]
fn a_trace_in_tiles_is_the_whole_render() {
    use wurld_web::trace::{CpuTrace, trace_settings};
    let mut engine = engine();
    let place = library().join("places/pebble-flat/place.json");
    assert_eq!(
        parse(engine.set_graph(&std::fs::read_to_string(place).unwrap()))["ok"],
        true
    );
    assert_eq!(parse(engine.cook_open(0.0, 24.0, 0, ""))["ok"], true);
    let whole = engine.path_trace(72, 40, 2, "", 0.0).unwrap();
    let (scene, _) = engine.scene().unwrap();
    let settings = trace_settings(72, 40, 2, "", 0.0).unwrap();

    let mut alone = CpuTrace::new(scene, &settings);
    assert_eq!((alone.tile_count(), alone.tile_rect(5)), (6, [64, 32, 8, 8]));
    assert_eq!(alone.progress(), 0.0);
    assert!(alone.pixels().iter().all(|&b| b == 0), "nothing is traced yet");
    let mut steps = 0;
    while alone.step().is_some() {
        steps += 1;
        // What is there so far is already the final picture's.
        let so_far = alone.pixels();
        let agree = so_far
            .as_chunks::<4>()
            .0
            .iter()
            .zip(whole.as_chunks::<4>().0)
            .all(|(a, b)| a[3] == 0 || a == b);
        assert!(agree, "after {steps} tiles");
    }
    assert_eq!(steps, 6);
    assert!(alone.done());
    assert_eq!(alone.pixels(), whole);

    // Two workers: each built the scene; one traces the odd tiles and posts them over.
    let mut gatherer = CpuTrace::new(scene, &settings);
    let helper = CpuTrace::new(scene, &settings);
    for index in (1..6).step_by(2) {
        gatherer.put_tile(index, &helper.render_tile(index)).unwrap();
    }
    assert!(gatherer.put_tile(0, &[0.0; 5]).is_err());
    let mut own = Vec::new();
    while let Some(index) = gatherer.step() {
        own.push(index);
    }
    assert_eq!(own, [0, 2, 4]);
    assert_eq!(gatherer.pixels(), whole);
}

/// Draws the library's places with the realtime renderer. Set
/// `WURLD_TEST_IMAGES` to a folder to keep the frames as PPM files.
/// Nearly all of its time is cooking the places; the drawing is seconds.
#[test]
fn draws_every_place() {
    const LAVAPIPE: &str = "/usr/share/vulkan/icd.d/lvp_icd.json";
    if std::env::var_os("VK_ICD_FILENAMES").is_none() && Path::new(LAVAPIPE).exists() {
        // SAFETY: no other thread of this test binary reads or writes this variable.
        unsafe { std::env::set_var("VK_ICD_FILENAMES", LAVAPIPE) };
    }
    // Small and under a ceiling: this test is that every place gets through the renderer
    // and shows something, on a software rasteriser too. Without the ceiling a forest draws
    // 700 million triangles a frame (the budget only thins what is small on screen), which
    // is minutes there. `wurld-gpu`'s own tests check the pictures at full quality.
    let (width, height) = (320, 180);
    let settings = wurld_gpu::GpuSettings {
        width,
        height,
        msaa: 1,
        shadow_resolution: 256,
        triangle_budget: 500_000,
        triangle_limit: 1_500_000,
        instance_budget: 200_000,
        // The cast's hair is 25 million ribbon vertices, 1.6 GB; a software rasteriser keeps
        // buffers in main memory.
        curve_budget: 1_000_000,
        ..Default::default()
    };
    let mut renderer = match pollster::block_on(wurld_gpu::Renderer::new_headless(settings)) {
        Ok(renderer) => renderer,
        Err(wurld_gpu::GpuError::NoAdapter(reason)) if std::env::var_os("WURLD_REQUIRE_GPU").is_none() => {
            eprintln!("skipped: no graphics adapter ({reason})");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    let mut engine = engine();
    let mut places = Vec::new();
    files(&library().join("places"), &mut places);
    places.sort();
    let mut drawn = 0;
    for path in places.iter().filter(|p| p.ends_with("place.json")) {
        let id = path
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            parse(engine.set_graph(&std::fs::read_to_string(path).unwrap()))["ok"],
            true,
            "{id}"
        );
        let cooked = parse(engine.cook_open(0.0, 24.0, 0, ""));
        assert_eq!(cooked["ok"], true, "{id}: {cooked}");
        eprintln!(
            "{id}: {} instances of {} meshes, {} polygons",
            cooked["scene"]["instances"], cooked["scene"]["meshes"], cooked["scene"]["polygons"]
        );
        let (scene, _) = engine.scene().unwrap();
        let camera = scene
            .cameras
            .first()
            .cloned()
            .unwrap_or_else(|| serde_json::from_value(cooked["scene"]["framing"].clone()).unwrap());
        let start = std::time::Instant::now();
        renderer.set_scene(scene).unwrap();
        renderer.render(&camera, 2.0).unwrap();
        let pixels = pollster::block_on(renderer.read_rgba8()).unwrap();
        eprintln!("  drawn in {:.1} s", start.elapsed().as_secs_f32());
        // Something is in the picture: it is not one flat colour.
        let first = &pixels[..3];
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[..3].iter().zip(first).any(|(a, b)| a.abs_diff(*b) > 24)),
            "{id}"
        );
        if let Some(folder) = std::env::var_os("WURLD_TEST_IMAGES") {
            let mut out = format!("P6\n{width} {height}\n255\n").into_bytes();
            out.extend(pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]));
            std::fs::write(Path::new(&folder).join(format!("place-{id}.ppm")), out).unwrap();
        }
        drawn += 1;
    }
    assert!(drawn > 0);
}

/// What the viewer asks of a place: a ground to walk on, a map, its routes,
/// and a change of hour that cooks the sky and nothing else.
#[test]
fn a_viewer_walks_maps_and_changes_the_hour() {
    let mut engine = engine();
    let place = std::fs::read_to_string(library().join("places/fernwater/place.json")).unwrap();
    assert_eq!(parse(engine.set_graph(&place))["ok"], true);
    engine.set_override("tree_lod", "0").unwrap();
    engine.set_override("erosion", "2000").unwrap();
    let start = std::time::Instant::now();
    let cooked = parse(engine.cook_open(0.0, 24.0, 0, ""));
    assert_eq!(cooked["ok"], true, "{cooked}");
    let first = start.elapsed();

    let n = 256usize;
    let start = std::time::Instant::now();
    let map = engine.ground_map(n as u32, 0.0, 0.0, 0.0, 0.0).unwrap();
    let mapped = start.elapsed();
    assert_eq!(map.len(), 8 + 3 * n * n);
    assert_eq!(map[0] as usize, n);
    let (height, rest) = map[8..].split_at(n * n);
    let (cover, water) = rest.split_at(n * n);
    assert!(height.iter().all(|h| h.is_finite()), "every cell has a height");
    let (low, high) = height
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(*h), b.max(*h)));
    assert!(high - low > 20.0, "a valley has relief: {low} to {high}");
    assert!(cover.iter().filter(|c| **c > 3.0).count() > 100, "trees stand on it");
    // The stream is seen where its surface is above its bed.
    let wet = (0..n * n).filter(|&i| water[i] > height[i]).count();
    assert!(wet > 20 && wet < n * n / 4, "{wet} wet cells");

    // A window of it at a finer grain is the same ground.
    let near = engine.ground_map(64, -64.0, -64.0, 128.0, 128.0).unwrap();
    assert_eq!((near[1], near[3]), (-64.0, 128.0));
    let centre = |map: &[f32], n: usize| {
        let (u, v) = ((0.0 - map[1]) / map[3] * n as f32, (0.0 - map[2]) / map[4] * n as f32);
        map[8 + v as usize * n + u as usize]
    };
    assert!((centre(&near, 64) - centre(&map, n)).abs() < 6.0);

    let routes = parse(engine.routes(0.1));
    let route = &routes[0];
    assert_eq!(route["name"], "overview");
    let poses = route["poses"].as_array().unwrap();
    assert_eq!(poses.len() % 7, 0);
    assert!(poses.len() as f64 / 7.0 >= route["duration"].as_f64().unwrap() / 0.1);
    assert!(parse(engine.subjects()).is_array());

    // The hour moves the sun; no geometry is cooked again.
    engine.set_override("hour", "17.5").unwrap();
    let start = std::time::Instant::now();
    let evening = parse(engine.cook_open(0.0, 24.0, 0, ""));
    let again = start.elapsed();
    assert_eq!(evening["ok"], true, "{evening}");
    let nodes = evening["stats"]["nodes"].as_array().unwrap();
    assert!(
        nodes
            .iter()
            .all(|node| node["type"].as_str().unwrap().starts_with("scene_")),
        "only scene nodes cook for a new hour: {nodes:?}"
    );
    assert_ne!(evening["scene"]["sun"], cooked["scene"]["sun"]);
    println!(
        "cook {first:?}, map {mapped:?}, new hour {again:?} ({} nodes)",
        nodes.len()
    );
}
