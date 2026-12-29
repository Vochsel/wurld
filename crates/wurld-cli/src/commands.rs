//! The production commands of the `wurld` binary: `make`, `status`, `review`.

use crate::{Cli, RunOptions};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use wurld_cli::device::{self, Device, Speed};
use wurld_cli::make::{DeviceBackend, find_production};
use wurld_cli::script::{Built, build, find_scripts};
use wurld_pipeline::run::{MakeOptions, Ran, Stage};

/// The production's path, and the library if one was given or the name is an id.
fn locate(cli: &Cli, production: &Path) -> (PathBuf, Option<PathBuf>) {
    let library = cli.library.clone();
    let fallback = library.clone().unwrap_or_else(|| PathBuf::from("library"));
    (find_production(production, &fallback), library)
}

#[allow(clippy::too_many_arguments)]
pub fn make(
    cli: &Cli,
    production: &Path,
    run: &RunOptions,
    stage: &Option<String>,
    shot: &Option<String>,
    dry_run: bool,
    force: bool,
    jobs: usize,
    device: Device,
) -> Result<ExitCode, String> {
    let (path, library) = locate(cli, production);
    // The pipeline reads compiled graph files and hashes them for its caches,
    // so the scripts of the production and the library are compiled first.
    let folder = if path.is_dir() {
        path.clone()
    } else {
        path.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let real = wurld_cli::library_for(&folder.join("production.json"), library.as_deref());
    let roots = [
        folder.join("places"),
        folder.join("assets"),
        real.join("places"),
        real.join("assets"),
    ];
    for (script, built) in build(&find_scripts(&roots), dry_run) {
        match built {
            Built::Written if dry_run => eprintln!("stale: {} (compiled by a real run)", script.display()),
            Built::Written => eprintln!("compiled {}", script.display()),
            Built::Failed(error) => return Err(error),
            Built::Current | Built::Module => {}
        }
    }
    let options = MakeOptions {
        quality: run.quality()?,
        stage: stage.as_deref().map(Stage::parse).transpose()?,
        shot: shot.clone(),
        dry_run,
        force,
        jobs,
        out: run.out.clone(),
        library,
    };
    let report = wurld_pipeline::make(&path, &options, &DeviceBackend(device), &|line| eprintln!("{line}"))?;
    println!(
        "{} at {}{}: {}",
        report.production,
        report.quality.name(),
        if dry_run { " (dry run)" } else { "" },
        report.out.display()
    );
    print!("{}", report.table());
    if dry_run {
        return Ok(ExitCode::SUCCESS);
    }
    println!("  {:.1} s in all", report.seconds);
    if let Some((stage, error)) = report.failed() {
        eprintln!("error: {} failed: {error}", stage.name());
        return Ok(ExitCode::FAILURE);
    }
    for stage in &report.stages {
        if matches!(stage.ran, Ran::Done | Ran::Cached) && matches!(stage.stage, Stage::Deliver | Stage::Qc) {
            for output in &stage.outputs {
                println!("  {}", report.out.join(output).display());
            }
        }
    }
    if report
        .stages
        .iter()
        .any(|s| s.stage == Stage::Qc && matches!(s.ran, Ran::Done | Ran::Cached))
    {
        println!(
            "next: wurld review {} --quality {}",
            production.display(),
            report.quality.name()
        );
    }
    Ok(ExitCode::SUCCESS)
}

pub fn status(cli: &Cli, production: &Path, run: &RunOptions, json: bool) -> Result<ExitCode, String> {
    let (path, library) = locate(cli, production);
    let status = wurld_pipeline::status(&path, run.quality()?, library.as_deref(), run.out.as_deref())?;
    if json {
        println!("{}", serde_json::to_string_pretty(&status).map_err(|e| e.to_string())?);
    } else {
        print!("{}", status.table());
    }
    Ok(ExitCode::SUCCESS)
}

pub fn review(cli: &Cli, production: &Path, run: &RunOptions, json: bool, apply: bool) -> Result<ExitCode, String> {
    let (path, library) = locate(cli, production);
    let review = wurld_pipeline::review::review(&path, run.quality()?, library.as_deref(), run.out.as_deref())?;
    if json {
        println!("{}", serde_json::to_string_pretty(&review).map_err(|e| e.to_string())?);
    } else {
        print!("{}", review.text());
    }
    if apply {
        let folder = if path.is_dir() {
            path.clone()
        } else {
            path.parent().unwrap_or(Path::new(".")).to_path_buf()
        };
        let done = wurld_pipeline::review::apply_fixes(&folder, &review.findings)?;
        for line in &done {
            eprintln!("applied {line}");
        }
        eprintln!("{} fix(es) applied; run `wurld make` again", done.len());
    }
    Ok(if review.summary.errors > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// `wurld bench`: the same frame on the CPU and on the GPU, timed.
pub fn bench(
    cli: &Cli,
    file: &Path,
    context: &wurld_graph::CookContext,
    camera: Option<&str>,
    size: &str,
    samples: u32,
    device: Device,
) -> Result<ExitCode, String> {
    let library = wurld_cli::library_for(file, cli.library.as_deref());
    let (graph, mut evaluator) = wurld_cli::open(file, &library)?;
    let scene =
        wurld_cli::cook_scene(&graph, &mut evaluator, context).map_err(|e| format!("{}: {e}", file.display()))?;
    let (width, height) = wurld_cli::shoot::parse_size(size)?;
    let settings = wurld_render::RenderSettings {
        width,
        height,
        samples: samples.max(1),
        camera: Some(wurld_cli::shoot::find_camera(&scene, camera)?),
        time: (context.frame / context.fps.max(1e-9)) as f32,
        ..Default::default()
    };
    let pixels = width as u64 * height as u64;
    println!(
        "{} at {width}x{height}, {} samples timed",
        file.display(),
        settings.samples
    );
    println!(
        "{:<40} {:>9} {:>9} {:>12} {:>10}",
        "device", "setup s", "trace s", "paths/s", "samples/s"
    );
    let row = |speed: &Speed| {
        println!(
            "{:<40} {:>9.2} {:>9.2} {:>12.0} {:>10.2}",
            speed.name,
            speed.setup_seconds,
            speed.seconds,
            speed.paths_per_second,
            speed.samples_per_second(pixels)
        );
    };
    let cpu = (device != Device::Gpu).then(|| device::bench_cpu(&scene, &settings));
    if let Some(cpu) = &cpu {
        row(cpu);
    }
    if device == Device::Cpu {
        return Ok(ExitCode::SUCCESS);
    }
    // `auto` times only a hardware adapter, as `auto` would render on nothing else.
    match device::bench_gpu(&scene, &settings, device == Device::Gpu) {
        Ok(gpu) => {
            row(&gpu);
            if let Some(cpu) = &cpu {
                println!(
                    "the GPU is {:.2} times the CPU",
                    gpu.paths_per_second / cpu.paths_per_second
                );
            }
        }
        Err(reason) if device == Device::Auto => {
            println!("no GPU timed: {reason}");
            println!("`--device gpu` times whatever adapter there is, software included");
        }
        Err(reason) => return Err(reason),
    }
    Ok(ExitCode::SUCCESS)
}
