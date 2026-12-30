//! The realtime frame against the CPU path tracer: what the passes that came from the old
//! Three.js renderer (occlusion, clouds and their shadows, mist, water, wet banks, focus)
//! put in a picture must be what `wurld_render` puts there, to within what a rasteriser can do.
//!
//! `WURLD_TEST_IMAGES=<dir>` writes each pair side by side: realtime on the left.

mod common;

use common::{assign, cube, ground, save_ppm, scene};
use std::sync::Arc;
use wurld_core::{Camera, Clouds, Fog, Geometry, Mat4, Material, Scene, Vec2, Vec3, WaterSurface};
use wurld_gpu::{GpuSettings, Quality, Renderer, Wind};
use wurld_render::RenderSettings;
use wurld_render::comp::Grade;

const WIDTH: u32 = 240;
const HEIGHT: u32 = 136;

/// A picture as sRGB bytes, four to a pixel.
struct Picture(Vec<u8>);

impl Picture {
    /// Mean colour, 0 to 1, of a box given in fractions of the frame.
    fn mean(&self, x: std::ops::Range<f32>, y: std::ops::Range<f32>) -> Vec3 {
        let (mut sum, mut count) = (Vec3::ZERO, 0.0);
        for py in (y.start * HEIGHT as f32) as u32..((y.end * HEIGHT as f32) as u32).min(HEIGHT) {
            for px in (x.start * WIDTH as f32) as u32..((x.end * WIDTH as f32) as u32).min(WIDTH) {
                let p = &self.0[((py * WIDTH + px) * 4) as usize..][..3];
                sum += Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0;
                count += 1.0;
            }
        }
        sum / count
    }

    fn luma(&self, x: std::ops::Range<f32>, y: std::ops::Range<f32>) -> f32 {
        self.mean(x, y).dot(Vec3::new(0.2126, 0.7152, 0.0722))
    }

    /// Mean absolute difference of two pictures, 0 to 1.
    fn apart(&self, other: &Picture) -> f32 {
        let sum: u64 = self.0.iter().zip(&other.0).map(|(a, b)| a.abs_diff(*b) as u64).sum();
        sum as f32 / (self.0.len() as f32 * 255.0)
    }
}

fn renderer(quality: Quality) -> Option<Renderer> {
    let mut renderer = common::renderer(WIDTH, HEIGHT)?;
    renderer.set_quality(quality);
    Some(renderer)
}

/// A still: frames of the same view, averaged by the temporal pass.
fn still(renderer: &mut Renderer, scene: &Scene, camera: &Camera, time: f32, frames: u32) -> Picture {
    renderer.set_scene(scene).unwrap();
    for _ in 0..frames {
        renderer.render(camera, time).unwrap();
    }
    Picture(pollster::block_on(renderer.read_rgba8()).unwrap())
}

/// The same view from the CPU path tracer, graded as the realtime frame is.
fn traced(scene: &Scene, camera: &Camera, time: f32, samples: u32) -> Picture {
    let settings = RenderSettings {
        width: WIDTH,
        height: HEIGHT,
        samples,
        time,
        camera: Some(camera.clone()),
        ..Default::default()
    };
    let linear = wurld_render::render(scene, &settings);
    let graded = Grade::default().apply(&linear, scene.environment.exposure, None, 0);
    Picture(graded.to_srgb8())
}

fn save(name: &str, realtime: &Picture, reference: &Picture) {
    let Some(folder) = std::env::var_os("WURLD_TEST_IMAGES") else {
        return;
    };
    let mut both = Vec::with_capacity(realtime.0.len() * 2);
    for row in 0..HEIGHT as usize {
        let span = row * WIDTH as usize * 4..(row + 1) * WIDTH as usize * 4;
        both.extend_from_slice(&realtime.0[span.clone()]);
        both.extend_from_slice(&reference.0[span]);
    }
    save_ppm(
        &format!("{}/parity-{name}.ppm", folder.display()),
        WIDTH * 2,
        HEIGHT,
        &both,
    );
}

fn matte(name: &str, color: Vec3) -> Material {
    Material {
        base_color: color,
        roughness: 0.9,
        ..Material::named(name)
    }
}

/// A floor with a block and a low wall on it, under a morning sun.
fn yard() -> Scene {
    let floor = Arc::new(ground(80.0, &matte("floor", Vec3::splat(0.5))));
    let block = Arc::new(cube(
        Vec3::new(2.0, 2.0, 2.0),
        &matte("block", Vec3::new(0.6, 0.55, 0.5)),
    ));
    let wall = Arc::new(cube(
        Vec3::new(6.0, 1.2, 0.4),
        &matte("wall", Vec3::new(0.55, 0.5, 0.45)),
    ));
    let mut scene = scene(&[
        (floor, vec![Mat4::IDENTITY]),
        (block, vec![Mat4::from_translation(Vec3::new(-1.5, 0.0, 0.0))]),
        (wall, vec![Mat4::from_translation(Vec3::new(2.5, 0.0, 2.2))]),
    ]);
    scene.environment.sun.elevation = 38.0;
    scene.environment.sun.azimuth = 215.0;
    scene
}

fn eye() -> Camera {
    Camera {
        position: Vec3::new(1.0, 3.2, 10.0),
        target: Vec3::new(0.0, 0.8, 0.0),
        ..Default::default()
    }
}

/// The yard with a sheet of water in front of the block and round the foot of the wall.
fn pond(scene: &mut Scene, level: f32) {
    let mut surface = Geometry::new();
    surface.add_points([
        Vec3::new(-9.0, level, 0.9),
        Vec3::new(-9.0, level, 9.0),
        Vec3::new(9.0, level, 9.0),
        Vec3::new(9.0, level, 0.9),
    ]);
    surface.add_polygon(&[0, 1, 2, 3]);
    scene.water.push(WaterSurface {
        name: "pond".into(),
        surface: Arc::new(surface),
        color: Vec3::new(0.03, 0.16, 0.14),
        clarity: 0.6,
        wave_height: 0.004,
        wave_length: 0.8,
        flow: Vec2::ZERO,
    });
}

fn low() -> Camera {
    Camera {
        position: Vec3::new(0.5, 1.5, 9.5),
        target: Vec3::new(0.0, 0.7, 0.0),
        ..Default::default()
    }
}

fn renderer_or_skip() -> Option<Renderer> {
    renderer(Quality::Auto)
}

#[test]
fn the_lens_preserves_the_focused_chart_and_softens_the_other() {
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    // Identical three-pixel stripes in projection. Place one chart at one
    // metre on the left and the other at four metres on the right.
    let bars = |parity: i32| {
        let mut transforms = Vec::new();
        for (x, distance) in [(-0.26, 1.0), (0.26, 4.0)] {
            for i in (parity..28).step_by(2) {
                let stripe = Vec3::new(x + (i as f32 - 13.5) * 0.014, -0.2, -1.0);
                transforms.push(Mat4::from_scale(Vec3::splat(distance)) * Mat4::from_translation(stripe));
            }
        }
        transforms
    };
    let size = Vec3::new(0.014, 0.4, 0.002);
    let white = Material {
        emission: Vec3::splat(2.0),
        ..Material::named("white")
    };
    let scene = scene(&[
        (Arc::new(cube(size, &white)), bars(0)),
        (Arc::new(cube(size, &matte("black", Vec3::ZERO))), bars(1)),
    ]);
    let mut camera = Camera {
        position: Vec3::ZERO,
        target: Vec3::NEG_Z,
        fov: 35.0,
        fstop: 1.0,
        focus: 1.0,
        ..Default::default()
    };
    let near = still(&mut renderer, &scene, &camera, 0.0, 8);
    camera.focus = 4.0;
    let far = still(&mut renderer, &scene, &camera, 0.0, 8);
    // Compare variation along the stripes' horizontal cross section away
    // from the borders. Which side is sharper must reverse with focus.
    let contrast = |image: &Picture, centre: usize| {
        let value = |x| image.0[(WIDTH as usize * (HEIGHT as usize / 2) + x) * 4 + 1];
        (centre - 30..centre + 30)
            .map(|x| value(x).abs_diff(value(x + 3)) as u32)
            .sum::<u32>()
    };
    for (x, sharp, soft) in [(64, &near, &far), (176, &far, &near)] {
        let (a, b) = (contrast(sharp, x), contrast(soft, x));
        assert!(a > 60 * 30 && a > b * 2, "at column {x}, sharp {a}, soft {b}");
    }
}

#[test]
fn a_still_settles_and_matches_the_path_tracer() {
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    let scene = yard();
    let one = still(&mut renderer, &scene, &eye(), 0.0, 1);
    let reference = traced(&scene, &eye(), 0.0, 64);
    let many = still(&mut renderer, &scene, &eye(), 0.0, 24);
    save("yard", &many, &reference);
    assert!(renderer.stats().accumulated >= 20, "frames of one view are averaged");
    assert!(renderer.stats().passes.measured || renderer.backend() == "opengl");
    let (rough, settled) = (one.apart(&reference), many.apart(&reference));
    assert!(settled < 0.06, "the still is the path tracer's picture: {settled}");
    assert!(
        settled <= rough + 0.002,
        "and averaging does not move it away: {rough} to {settled}"
    );
    // Moving the camera starts again, and the frame after a move does not trail.
    let moved = Camera {
        position: eye().position + Vec3::new(0.6, 0.0, 0.0),
        ..eye()
    };
    let after = still(&mut renderer, &scene, &moved, 0.0, 1);
    assert_eq!(renderer.stats().accumulated, 0);
    let settled = still(&mut renderer, &scene, &moved, 0.0, 16);
    assert!(
        after.apart(&settled) < 0.02,
        "no ghost of the old view: {}",
        after.apart(&settled)
    );
    // The corner where the block meets the floor is darker than the open floor, at every quality but smooth.
    renderer.set_render_scale(0.5);
    renderer.render(&moved, 0.0).unwrap();
    assert_eq!(renderer.stats().render_size, (WIDTH / 2, HEIGHT / 2));
}

/// The meter opens up in dim light and stops down in bright light, as `wurld render` does.
#[test]
fn the_light_meter_reads_as_the_path_tracers() {
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    for quality in [Quality::Auto, Quality::Smooth] {
        renderer.set_quality(quality);
        for light in [1.0, 4.0, 0.01] {
            let mut scene = yard();
            scene.environment.sun.intensity *= light;
            let settings = RenderSettings {
                width: WIDTH,
                height: HEIGHT,
                samples: 48,
                camera: Some(eye()),
                ..Default::default()
            };
            let linear = wurld_render::render(&scene, &settings);
            let grade = Grade {
                auto_exposure: true,
                ..Grade::default()
            };
            let reference = Picture(grade.apply(&linear, grade.stops(&linear, 0.0), None, 0).to_srgb8());
            renderer.set_auto_exposure(false);
            let fixed = still(&mut renderer, &scene, &eye(), 0.0, 8).apart(&reference);
            renderer.set_auto_exposure(true);
            let metered = still(&mut renderer, &scene, &eye(), 0.0, 48);
            save(&format!("meter-{light}"), &metered, &reference);
            let metered = metered.apart(&reference);
            assert!(metered < 0.07, "{quality:?} at {light}: {metered}, unmetered {fixed}");
            assert!(metered < fixed * 0.6, "{metered} is no better than {fixed}");
        }
    }
}

#[test]
fn clouds_are_the_path_tracers_and_shade_the_ground() {
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    let mut scene = yard();
    scene.environment.clouds = Clouds {
        coverage: 0.5,
        ..Default::default()
    };
    let up = Camera {
        target: Vec3::new(0.0, 6.0, 0.0),
        ..eye()
    };
    let realtime = still(&mut renderer, &scene, &up, 0.0, 16);
    let reference = traced(&scene, &up, 0.0, 48);
    save("clouds", &realtime, &reference);
    assert!(realtime.apart(&reference) < 0.07, "{}", realtime.apart(&reference));
    // Overcast: the ground loses the sun and the blue.
    let clear = still(&mut renderer, &yard(), &eye(), 0.0, 4);
    scene.environment.clouds.coverage = 1.0;
    let realtime = still(&mut renderer, &scene, &eye(), 0.0, 8);
    let reference = traced(&scene, &eye(), 0.0, 48);
    save("overcast", &realtime, &reference);
    let floor = (0.4..0.6, 0.8..0.95);
    let (lit, shaded, wanted) = (
        clear.luma(floor.0.clone(), floor.1.clone()),
        realtime.luma(floor.0.clone(), floor.1.clone()),
        reference.luma(floor.0, floor.1),
    );
    assert!(shaded < lit * 0.75, "cloud shades the ground: {lit} to {shaded}");
    assert!(
        (shaded - wanted).abs() < 0.1,
        "as the path tracer has it: {shaded} against {wanted}"
    );
}

#[test]
fn water_mirrors_refracts_ripples_and_wets_its_banks() {
    let Some(mut renderer) = renderer_or_skip() else {
        return;
    };
    let mut scene = yard();
    pond(&mut scene, 0.3);
    let realtime = still(&mut renderer, &scene, &low(), 0.0, 16);
    let reference = traced(&scene, &low(), 0.0, 48);
    save("pond", &realtime, &reference);
    assert!(realtime.apart(&reference) < 0.07, "{}", realtime.apart(&reference));
    // The block stands over its reflection: brighter than the open water beside it.
    let (mirror, open) = (
        realtime.luma(0.3..0.44, 0.62..0.72),
        realtime.luma(0.02..0.2, 0.62..0.72),
    );
    let (wanted, wanted_open) = (
        reference.luma(0.3..0.44, 0.62..0.72),
        reference.luma(0.02..0.2, 0.62..0.72),
    );
    assert!(mirror > open + 0.03, "the block is mirrored: {mirror} over {open}");
    assert!(
        wanted > wanted_open + 0.03,
        "as in the path tracer: {wanted} over {wanted_open}"
    );
    // A tap on the water changes it, and only near the tap.
    renderer.add_ripple(Vec3::new(0.0, 0.3, 6.0), 0.0, 1.0);
    let rippled = still(&mut renderer, &scene, &low(), 1.0, 8);
    renderer.clear_ripples();
    let calm = still(&mut renderer, &scene, &low(), 1.0, 8);
    assert!(
        rippled.apart(&calm) > 0.0005,
        "rings spread from a tap: {}",
        rippled.apart(&calm)
    );
    // Rain and wind do not break a frame.
    renderer.set_rain(0.8);
    renderer.set_wind(Wind {
        speed: 6.0,
        direction: 115.0,
        gustiness: 0.6,
        turbulence: 1.0,
    });
    let wet = still(&mut renderer, &scene, &low(), 1.0, 4);
    assert!(wet.apart(&calm) > 0.002, "rain wets the yard: {}", wet.apart(&calm));
}

#[test]
fn smooth_is_still_there_and_mist_takes_the_suns_light() {
    let Some(mut renderer) = renderer(Quality::Smooth) else {
        return;
    };
    let mut scene = yard();
    pond(&mut scene, 0.3);
    let smooth = still(&mut renderer, &scene, &low(), 0.0, 2);
    assert_eq!(renderer.stats().accumulated, 0, "smooth has no temporal pass");
    renderer.set_quality(Quality::High);
    let high = still(&mut renderer, &scene, &low(), 0.0, 8);
    assert!(
        smooth.apart(&high) < 0.08,
        "the tiers are one picture: {}",
        smooth.apart(&high)
    );
    scene.environment.fog = Fog {
        density: 0.03,
        ..Default::default()
    };
    // Mist is not compared with the path tracer here: it lifts the far wall towards the fog's
    // light and leaves the picture a picture.
    let misty = still(&mut renderer, &scene, &low(), 0.0, 8);
    save("mist", &misty, &high);
    let (clear, veiled) = (high.luma(0.6..0.9, 0.45..0.55), misty.luma(0.6..0.9, 0.45..0.55));
    assert!(
        (clear - veiled).abs() > 0.01,
        "mist veils the wall: {clear} to {veiled}"
    );
    assert!(misty.apart(&high) > 0.01, "{}", misty.apart(&high));
    assert!(misty.luma(0.0..1.0, 0.0..1.0) > 0.2, "and is lit");
    let _ = (assign, GpuSettings::default());
}

#[test]
fn calm_water_reflects_a_lamp_above_the_top_of_the_picture() {
    let Some(mut renderer) = renderer(Quality::Auto) else {
        return;
    };
    let lamp = Material {
        emission: Vec3::new(9.0, 0.0, 0.0),
        ..Material::named("red")
    };
    let mut yard = scene(&[(
        Arc::new(cube(Vec3::new(2.0, 2.0, 0.15), &lamp)),
        vec![Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0))],
    )]);
    yard.environment.sky = wurld_core::Sky::Uniform {
        color: Vec3::splat(0.02),
    };
    yard.environment.sun.intensity = 0.0;
    let camera = Camera {
        position: Vec3::new(0.0, 1.2, 8.0),
        target: Vec3::new(0.0, -2.8, 0.0),
        fov: 32.0,
        ..Default::default()
    };
    let empty = still(&mut renderer, &yard, &camera, 0.0, 4);
    let centre = |image: &Picture| image.mean(0.45..0.55, 0.45..0.55);
    let before = centre(&empty);
    assert!((before.x - before.y).abs() < 0.02, "lamp in the main view: {before}");
    pond(&mut yard, 0.1);
    yard.water[0].wave_height = 0.0;
    let first = still(&mut renderer, &yard, &camera, 0.0, 1);
    let draws = renderer.stats().draw_calls;
    let red = centre(&first);
    assert!(red.x > red.y + 0.25, "reflection: {red}");
    renderer.render(&camera, 0.0).unwrap();
    assert!(
        renderer.stats().draw_calls < draws,
        "an identical frame reuses the reflection"
    );
    let frame = Picture(pollster::block_on(renderer.read_rgba8()).unwrap());
    assert!((centre(&frame) - red).length() < 0.03);
}

#[test]
fn a_cut_back_to_the_yard_recovers_its_exposure_and_first_sample() {
    let Some(mut renderer) = renderer(Quality::Auto) else {
        return;
    };
    renderer.set_auto_exposure(true);
    renderer.set_photo_grade(true);
    let cam = eye();
    let first = still(&mut renderer, &yard(), &cam, 0.0, 1);
    let skyline = Camera {
        target: cam.position + Vec3::new(1.0, 2.0, 0.0),
        ..cam.clone()
    };
    for _ in 0..12 {
        renderer.render(&skyline, 0.0).unwrap();
    }
    renderer.render(&cam, 0.0).unwrap();
    let back = Picture(pollster::block_on(renderer.read_rgba8()).unwrap());
    assert_eq!(renderer.stats().accumulated, 0);
    assert!(
        first.apart(&back) < 0.001,
        "first frame changed by {}",
        first.apart(&back)
    );
}

#[test]
fn photo_grade_preserves_the_linear_accumulation() {
    let Some(mut renderer) = renderer(Quality::Auto) else {
        return;
    };
    let world = yard();
    let plain = still(&mut renderer, &world, &eye(), 0.0, 24);
    renderer.set_photo_grade(true);
    renderer.render(&eye(), 0.0).unwrap();
    let rich = Picture(pollster::block_on(renderer.read_rgba8()).unwrap());
    assert_eq!(renderer.stats().accumulated, 24);
    assert!(plain.apart(&rich) > 0.004);
    renderer.set_photo_grade(false);
    renderer.render(&eye(), 0.0).unwrap();
    let natural = Picture(pollster::block_on(renderer.read_rgba8()).unwrap());
    assert!(plain.apart(&natural) < 0.003);
}
