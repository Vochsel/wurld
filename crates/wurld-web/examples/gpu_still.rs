//! Draws a place with the realtime renderer and saves it as a PPM:
//!
//!   cargo run --release -p wurld-web --example gpu_still -- character-studio out.ppm 640x640 who=pip
//!
//! `name=value` sets a parameter of the place. Options of the renderer start with `@`:
//! `@camera=main`, `@quality=smooth|auto|high`, `@frames=16`, `@time=2.5`, `@scale=0.5`, `@limit=4000000`,
//! `@rain=0.7`, `@ripple=x,y,z,age;...`.
//!
//! Works on any adapter. With no GPU, set `VK_ICD_FILENAMES` to Mesa's software Vulkan.

use std::path::{Path, PathBuf};
use wurld_web::Engine;

fn files(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.path() {
            path if path.is_dir() => files(&path, out),
            path => out.push(path),
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(place), Some(out), Some(size)) = (args.next(), args.next(), args.next()) else {
        return Err("usage: gpu_still PLACE OUT.ppm WIDTHxHEIGHT [name=value]... [@option=value]...".into());
    };
    let (width, height) = size.split_once('x').ok_or("the size looks like 640x360")?;
    let (width, height): (u32, u32) = (width.parse()?, height.parse()?);
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library");
    let mut engine = Engine::new();
    let mut all = Vec::new();
    files(&library, &mut all);
    all.sort();
    for path in &all {
        let relative = path.strip_prefix(&library)?.to_string_lossy().replace('\\', "/");
        if relative.starts_with("assets/") && relative.ends_with(".json") {
            engine.add_asset(&std::fs::read_to_string(path)?)?;
        } else if relative.ends_with("/place.json") {
            engine.add_place(&std::fs::read_to_string(path)?)?;
        } else if !relative.ends_with(".story.json") {
            engine.add_data(&relative, std::fs::read(path)?);
        }
    }
    engine.set_graph(&std::fs::read_to_string(
        library.join("places").join(&place).join("place.json"),
    )?);
    let mut options = std::collections::BTreeMap::new();
    for pair in args {
        let (name, value) = pair.split_once('=').ok_or("parameters look like name=value")?;
        if let Some(option) = name.strip_prefix('@') {
            options.insert(option.to_owned(), value.to_owned());
            continue;
        }
        // Values are JSON; anything else is taken as text.
        if engine.set_override(name, value).is_err() {
            engine.set_override(name, &format!("{value:?}"))?;
        }
    }
    let option = |name: &str| options.get(name).map(String::as_str);
    let number = |name: &str, default: f32| option(name).and_then(|v| v.parse().ok()).unwrap_or(default);
    let clock = std::time::Instant::now();
    let info = engine.cook_open(0.0, 24.0, 0, "");
    let (scene, _) = engine.scene().ok_or(info)?;
    eprintln!("cooked in {:.1} s", clock.elapsed().as_secs_f32());
    let camera = match option("camera") {
        Some(name) => scene.cameras.iter().find(|c| c.name == name),
        None => scene.cameras.first(),
    }
    .ok_or("the place has no such camera")?
    .clone();
    let settings = wurld_gpu::GpuSettings {
        width,
        height,
        quality: option("quality").map_or(Ok(Default::default()), str::parse)?,
        render_scale: number("scale", 1.0),
        auto_exposure: number("meter", 1.0) > 0.0,
        triangle_limit: number("limit", 0.0) as usize,
        ..Default::default()
    };
    let mut renderer = pollster::block_on(wurld_gpu::Renderer::new_headless(settings))?;
    let clock = std::time::Instant::now();
    renderer.set_scene(scene)?;
    if let Some([speed, direction, gustiness, turbulence]) = engine.wind(number("time", 0.0)) {
        renderer.set_wind(wurld_gpu::Wind {
            speed,
            direction,
            gustiness,
            turbulence,
        });
    }
    for pair in option("ripple").into_iter().flat_map(|v| v.split(';')) {
        let v: Vec<f32> = pair.split(',').filter_map(|n| n.parse().ok()).collect();
        if let [x, y, z, age] = v[..] {
            renderer.add_ripple(wurld_core::Vec3::new(x, y, z), number("time", 0.0) - age, 1.0);
        }
    }
    if let Some(rain) = option("rain").and_then(|v| v.parse().ok()) {
        renderer.set_rain(rain);
    }
    eprintln!("uploaded in {:.1} s", clock.elapsed().as_secs_f32());
    // A still is many frames of the same view, each jittered, averaged.
    let frames = number("frames", 8.0) as usize;
    let clock = std::time::Instant::now();
    for _ in 0..frames.max(1) {
        renderer.render(&camera, number("time", 0.0))?;
    }
    let pixels = pollster::block_on(renderer.read_rgba8())?;
    let stats = renderer.stats();
    eprintln!(
        "{} frames in {:.1} s on {} ({}): {} triangles, {} draws, {} instances of {} placed, {} impostors",
        frames,
        clock.elapsed().as_secs_f32(),
        renderer.adapter_name(),
        renderer.backend(),
        stats.triangles,
        stats.draw_calls,
        stats.visible_instances,
        stats.placed,
        stats.impostors,
    );
    if stats.passes.measured {
        eprintln!("{:?}", stats.passes);
    }
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    ppm.extend(pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]));
    std::fs::write(out, ppm)?;
    Ok(())
}
