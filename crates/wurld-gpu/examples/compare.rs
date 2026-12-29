//! Renders a cooked scene (kept by `WURLD_DUMP_SCENE=scene.json wurld render ...`) with the
//! CPU path tracer and with the GPU one, writes the two pictures side by side (CPU left)
//! under one exposure, and prints how far apart they are.
//!
//! ```text
//! cargo run --release -p wurld-gpu --example compare -- scene.json out.png
//!     [--size 320x180] [--samples 16] [--camera main] [--shutter 0.02] [--time 1.5]
//!     [--no-clouds] [--denoise] [--pages-mb 8] [--gpu-only]
//! ```

use std::time::Instant;
use wurld_core::{Image, Scene};
use wurld_gpu::pt::{PathTracer, PtOptions, render_frame};
use wurld_render::comp::Grade;
use wurld_render::{DenoiseSettings, Frame, RenderSettings, denoise, render_frame_stats};

fn luminance(c: wurld_core::Vec3) -> f32 {
    c.dot(wurld_core::Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Mean absolute difference of the luminance of blocks of pixels, over their mean.
fn apart(a: &Image, b: &Image, block: u32) -> f32 {
    let (mut difference, mut total) = (0.0f64, 0.0f64);
    for by in (0..a.height).step_by(block as usize) {
        for bx in (0..a.width).step_by(block as usize) {
            let (mut la, mut lb) = (0.0f64, 0.0f64);
            for y in by..(by + block).min(a.height) {
                for x in bx..(bx + block).min(a.width) {
                    let i = (y * a.width + x) as usize;
                    let (pa, pb) = (a.pixels[i], b.pixels[i]);
                    la += luminance(wurld_core::Vec3::new(pa[0], pa[1], pa[2])) as f64;
                    lb += luminance(wurld_core::Vec3::new(pb[0], pb[1], pb[2])) as f64;
                }
            }
            difference += (la - lb).abs();
            total += 0.5 * (la + lb);
        }
    }
    (difference / total.max(1e-12)) as f32
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(input), Some(output)) = (args.first(), args.get(1)) else {
        eprintln!("usage: compare scene.json out.png [options]");
        std::process::exit(2);
    };
    let value = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let flag = |name: &str| args.iter().any(|a| a == name);
    let scene: Scene = serde_json::from_str(&std::fs::read_to_string(input).expect("the scene file")).expect("a scene");
    let mut settings = RenderSettings {
        width: 320,
        height: 180,
        samples: 16,
        ..Default::default()
    };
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
    settings.no_clouds = flag("--no-clouds");

    let options = PtOptions {
        allow_software: true,
        page_bytes: value("--pages-mb").map_or(0, |v| v.parse::<u64>().expect("megabytes") << 20),
        ..Default::default()
    };
    let mut tracer = pollster::block_on(PathTracer::new(options)).expect("a graphics adapter");
    let start = Instant::now();
    let (mut gpu, stats) = pollster::block_on(render_frame(&mut tracer, &scene, &settings)).expect("a GPU frame");
    let gpu_time = start.elapsed().as_secs_f64();
    println!(
        "gpu {gpu_time:.1} s on {} ({} pages of {} MB); {} triangles, {} instances",
        tracer.adapter().name,
        tracer.pages(),
        tracer.page_bytes() >> 20,
        stats.triangles,
        stats.instances
    );
    let start = Instant::now();
    let mut cpu: Frame = if flag("--gpu-only") {
        gpu.clone()
    } else {
        render_frame_stats(&scene, &settings).0
    };
    println!("cpu {:.1} s", start.elapsed().as_secs_f64());
    println!(
        "apart: beauty {:.4} (blocks of 8) {:.4} (whole), albedo {:.4}, normal {:.4}",
        apart(&cpu.beauty, &gpu.beauty, 8),
        apart(&cpu.beauty, &gpu.beauty, 1 << 20),
        apart(&cpu.albedo, &gpu.albedo, 8),
        apart(&cpu.normal, &gpu.normal, 8)
    );
    let ids = cpu.object_id.iter().zip(&gpu.object_id).filter(|(a, b)| a != b).count();
    let materials = cpu
        .material_id
        .iter()
        .zip(&gpu.material_id)
        .filter(|(a, b)| a != b)
        .count();
    let depth = cpu
        .depth
        .iter()
        .zip(&gpu.depth)
        .filter(|(a, b)| a.is_finite() != b.is_finite() || (a.is_finite() && (*a - *b).abs() > 1e-3 * a.abs().max(1.0)))
        .count();
    println!(
        "pixels that differ: object id {ids}, material id {materials}, depth {depth} of {}",
        cpu.depth.len()
    );
    if flag("--denoise") {
        denoise(&mut cpu, &DenoiseSettings::default());
        denoise(&mut gpu, &DenoiseSettings::default());
    }
    let grade = Grade::still();
    let stops = grade.stops(&cpu.beauty, scene.environment.exposure);
    let (left, right) = (
        grade.apply(&cpu.beauty, stops, None, 0),
        grade.apply(&gpu.beauty, stops, None, 0),
    );
    let mut both = Image::new(settings.width * 2, settings.height);
    for y in 0..settings.height {
        for x in 0..settings.width {
            both.pixels[(y * settings.width * 2 + x) as usize] = left.pixels[(y * settings.width + x) as usize];
            both.pixels[(y * settings.width * 2 + settings.width + x) as usize] =
                right.pixels[(y * settings.width + x) as usize];
        }
    }
    std::fs::write(output, wurld_io::encode_png(&both).expect("a png")).expect("writing the picture");
}
