//! Draws a place with the realtime renderer and saves it as a PPM:
//!
//!   cargo run --release -p wurld-web --example gpu_still -- character-studio out.ppm 640x640 who=pip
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
        return Err("usage: gpu_still PLACE OUT.ppm WIDTHxHEIGHT [name=value]...".into());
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
    for pair in args {
        let (name, value) = pair.split_once('=').ok_or("parameters look like name=value")?;
        // Values are JSON; anything else is taken as text.
        if engine.set_override(name, value).is_err() {
            engine.set_override(name, &format!("{value:?}"))?;
        }
    }
    let info = engine.cook_open(0.0, 24.0, 0, "");
    let (scene, _) = engine.scene().ok_or(info)?;
    let camera = scene.cameras.first().ok_or("the place has no camera")?.clone();
    let settings = wurld_gpu::GpuSettings {
        width,
        height,
        ..Default::default()
    };
    let mut renderer = pollster::block_on(wurld_gpu::Renderer::new_headless(settings))?;
    renderer.set_scene(scene)?;
    renderer.render(&camera, 0.0)?;
    let pixels = pollster::block_on(renderer.read_rgba8())?;
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    ppm.extend(pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]));
    std::fs::write(out, ppm)?;
    Ok(())
}
