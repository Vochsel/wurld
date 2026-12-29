//! `--device`: the same still on the CPU and on the GPU, and film takes kept per device.
//! The GPU parts need a graphics adapter (Mesa's software Vulkan will do); without one
//! they pass without running. Set `WURLD_REQUIRE_GPU=1` to fail instead.

use std::path::{Path, PathBuf};
use wurld_cli::device::Device;
use wurld_cli::film::{FilmOptions, film};
use wurld_cli::shoot::{StillOptions, shoot};
use wurld_graph::CookContext;

const LAVAPIPE: &str = "/usr/share/vulkan/icd.d/lvp_icd.json";

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library")
}

/// Whether `--device gpu` can render here.
fn gpu() -> bool {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if std::env::var_os("VK_ICD_FILENAMES").is_none() && Path::new(LAVAPIPE).exists() {
            // SAFETY: runs once, before any thread of this test binary makes a graphics instance.
            unsafe { std::env::set_var("VK_ICD_FILENAMES", LAVAPIPE) };
        }
    });
    match Device::Gpu.resolve() {
        Ok(_) => true,
        Err(reason) if std::env::var_os("WURLD_REQUIRE_GPU").is_none() => {
            eprintln!("skipped: {reason}");
            false
        }
        Err(reason) => panic!("{reason}"),
    }
}

#[test]
fn devices_are_named_and_the_cpu_is_always_there() {
    assert_eq!(Device::parse("auto"), Ok(Device::Auto));
    assert_eq!(Device::parse("gpu").unwrap().name(), "gpu");
    assert!(Device::parse("cuda").unwrap_err().contains("auto, cpu or gpu"));
    assert_eq!(Device::Cpu.resolve(), Ok(Device::Cpu));
    // `auto` is the CPU or a hardware GPU, and never an error.
    assert!(matches!(Device::Auto.resolve(), Ok(Device::Cpu | Device::Gpu)));
}

#[test]
fn a_still_is_the_same_picture_on_either_device() {
    if !gpu() {
        return;
    }
    let file = library().join("places/pebble-flat/place.json");
    let (graph, mut evaluator) = wurld_cli::open(&file, &library()).unwrap();
    let mut options = StillOptions {
        width: 96,
        height: 54,
        samples: 8,
        denoise: false,
        ..Default::default()
    };
    let context = CookContext::default();
    let cpu = shoot(&graph, &mut evaluator, &context, &options, None).unwrap();
    options.device = Device::Gpu;
    let gpu = shoot(&graph, &mut evaluator, &context, &options, None).unwrap();
    assert_eq!((cpu.device, gpu.device), (Device::Cpu, Device::Gpu));
    assert_eq!(cpu.stats, gpu.stats);
    // The graded pictures, pixel by pixel: the same samples went down both, so they differ
    // by rounding and by the few decisions the GPU makes with its own random numbers.
    let mut apart = 0.0f64;
    for (a, b) in cpu.picture.pixels.iter().zip(&gpu.picture.pixels) {
        apart += (0..3).map(|c| (a[c] - b[c]).abs() as f64).sum::<f64>() / 3.0;
    }
    apart /= cpu.picture.pixels.len() as f64;
    assert!(apart < 0.01, "the pictures are {apart} apart");
    assert_eq!(cpu.frame.object_id, gpu.frame.object_id);
}

#[test]
fn takes_are_cached_for_the_device_that_made_them() {
    if !gpu() {
        return;
    }
    let cache = std::env::temp_dir().join(format!("wurld-device-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cache);
    let story = library().join("places/pebble-flat/morning.story.json");
    let run = |device: Device| {
        let options = FilmOptions {
            cache: Some(cache.clone()),
            size: Some((64, 36)),
            samples: 2,
            draft: true,
            frames: Some((0, 1)),
            device,
            ..Default::default()
        };
        let report = film(&story, &library(), &options, &|_| {}).unwrap();
        // The cache keeps a folder per story.
        let takes = std::fs::read_dir(report.cache.join("takes")).unwrap().count();
        (report.rendered, report.reused, takes)
    };
    assert_eq!(run(Device::Cpu), (1, 0, 1));
    assert_eq!(
        run(Device::Gpu),
        (1, 0, 2),
        "a CPU take must not stand in for a GPU one"
    );
    assert_eq!(run(Device::Gpu), (0, 1, 2));
    assert_eq!(run(Device::Cpu), (0, 1, 2));
    let _ = std::fs::remove_dir_all(&cache);
}
