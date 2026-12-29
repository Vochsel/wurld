//! Renders a cooked scene kept by `WURLD_DUMP_SCENE=scene.json wurld render ...`,
//! so the renderer can be worked on without cooking (or building) anything else.
//!
//! ```text
//! cargo run --release -p wurld-render --features parallel --example look -- \
//!     scene.json out.png [--size 960x540] [--samples 32] [--camera main] [--shutter 0.02]
//!     [--exposure 0.5] [--no-denoise] [--film] [--raw] [--time 1.5] [--bounces 6]
//! ```

use std::time::Instant;
use wurld_core::Scene;
use wurld_render::comp::Grade;
use wurld_render::{DenoiseSettings, RenderSettings, denoise, render_frame_stats};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(input), Some(output)) = (args.first(), args.get(1)) else {
        eprintln!("usage: look scene.json out.png [options]");
        std::process::exit(2);
    };
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let flag = |name: &str| args.iter().any(|a| a == name);
    let start = Instant::now();
    let scene: Scene = serde_json::from_str(&std::fs::read_to_string(input).expect("the scene file")).expect("a scene");
    let loaded = start.elapsed().as_secs_f64();
    let mut settings = RenderSettings::default();
    if let Some((w, h)) = value("--size").as_deref().and_then(|s| s.split_once('x')) {
        settings.width = w.parse().expect("width");
        settings.height = h.parse().expect("height");
    }
    if let Some(samples) = value("--samples") {
        settings.samples = samples.parse().expect("samples");
    }
    if let Some(name) = value("--camera") {
        settings.camera = Some(scene.camera(&name).expect("a camera of that name").clone());
    }
    if let Some(shutter) = value("--shutter") {
        settings.shutter = shutter.parse().expect("shutter");
    }
    if let Some(time) = value("--time") {
        settings.time = time.parse().expect("time");
    }
    if let Some(bounces) = value("--bounces") {
        settings.max_bounces = bounces.parse().expect("bounces");
    }
    settings.no_clouds = flag("--no-clouds");
    let start = Instant::now();
    let (mut frame, stats) = render_frame_stats(&scene, &settings);
    let rendered = start.elapsed().as_secs_f64();
    let start = Instant::now();
    if !flag("--no-denoise") {
        denoise(&mut frame, &DenoiseSettings::default());
    }
    let mut grade = if flag("--film") { Grade::film() } else { Grade::still() };
    if flag("--raw") {
        grade = Grade::default();
    }
    grade.auto_exposure = false;
    grade.exposure += value("--exposure").map_or(0.0, |e| e.parse().expect("exposure"));
    let metered = if flag("--no-meter") {
        0.0
    } else {
        wurld_render::comp::meter(&frame.beauty)
    };
    println!("metered {metered:+.2} stops");
    if let Some(contrast) = value("--contrast") {
        grade.contrast = contrast.parse().expect("contrast");
    }
    if let Some(saturation) = value("--saturation") {
        grade.saturation = saturation.parse().expect("saturation");
    }
    if let Some(map) = value("--tone") {
        grade.tone_map = serde_json::from_str(&format!("\"{map}\"")).expect("a tone map");
    }
    let picture = grade.apply(&frame.beauty, scene.environment.exposure + metered, None, 0);
    if flag("--sheet") {
        use wurld_render::comp::ToneMap;
        for (name, map, contrast, saturation) in [
            ("agx", ToneMap::Agx, 1.08, 1.08),
            ("agx-c", ToneMap::Agx, 1.25, 1.3),
            ("punchy", ToneMap::AgxPunchy, 1.0, 1.0),
            ("aces", ToneMap::Aces, 1.0, 1.0),
        ] {
            let g = Grade {
                tone_map: map,
                contrast,
                saturation,
                ..grade.clone()
            };
            let picture = g.apply(&frame.beauty, scene.environment.exposure + metered, None, 0);
            let path = output.replace(".png", &format!("-{name}.png"));
            std::fs::write(path, wurld_io::encode_png(&picture).expect("a picture")).expect("the output file");
        }
    }
    if let Some(path) = value("--exr") {
        let channels = wurld_io::exr::rgba_channels("", &frame.beauty, true);
        std::fs::write(
            path,
            wurld_io::exr::encode(frame.width, frame.height, &channels).expect("an exr"),
        )
        .expect("the exr file");
    }
    std::fs::write(output, wurld_io::encode_png(&picture).expect("a picture")).expect("the output file");
    println!(
        "{output}: load {loaded:.1} s, render {rendered:.2} s, finish {:.2} s; {}x{} at {} spp; {} triangles, {} instances, {} objects",
        start.elapsed().as_secs_f64(),
        settings.width,
        settings.height,
        settings.samples,
        stats.triangles,
        stats.instances,
        stats.objects
    );
}
