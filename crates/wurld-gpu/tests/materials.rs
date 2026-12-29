//! Realtime material response on a small, evenly illuminated test card.

mod common;

use common::{ground, scene};
use std::sync::Arc;
use wurld_core::{
    Camera, Light, LightKind, Mat4, Material, Pattern, PatternSpace, Scene, Sky, Vec3, material::PatternLayer,
};
use wurld_gpu::{Quality, Renderer};

const SIDE: u32 = 64;

fn card(material: &Material, light: Vec3) -> Scene {
    let mut world = scene(&[(Arc::new(ground(12.0, material)), vec![Mat4::IDENTITY])]);
    world.environment.sky = Sky::Uniform { color: light };
    world.environment.sun.intensity = 0.0;
    world
}

/// The middle of the frame, staying clear of the edges of the test card.
fn sample(renderer: &mut Renderer, world: &Scene, shift: f32) -> Vec<Vec3> {
    let camera = Camera {
        position: Vec3::new(shift, 3.0, 0.0),
        target: Vec3::new(shift, 0.0, 0.0),
        up: Vec3::NEG_Z,
        ..Default::default()
    };
    renderer.set_scene(world).unwrap();
    renderer.render(&camera, 0.0).unwrap();
    let bytes = pollster::block_on(renderer.read_rgba8()).unwrap();
    let mut result = Vec::new();
    for y in 24..40 {
        for x in 24..40 {
            let p = &bytes[((SIDE * y + x) * 4) as usize..];
            result.push(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 255.0);
        }
    }
    result
}

fn mean(renderer: &mut Renderer, world: &Scene) -> Vec3 {
    let pixels = sample(renderer, world, 0.0);
    pixels.iter().copied().sum::<Vec3>() / pixels.len() as f32
}

#[test]
fn a_window_transmits_the_scene_and_its_sunlight_but_also_reflects_the_sky() {
    let Some(mut renderer) = common::renderer(SIDE, SIDE) else {
        return;
    };
    let red = Material {
        base_color: Vec3::new(0.7, 0.02, 0.01),
        ior: 1.0,
        ..Material::named("floor")
    };
    let pane = Material {
        base_color: Vec3::ONE,
        transmission: 1.0,
        roughness: 0.01,
        ior: 1.0,
        ..Material::named("glass")
    };
    let mut bare = card(&red, Vec3::new(0.02, 0.1, 0.8));
    bare.environment.sun.intensity = 0.65;
    bare.environment.sun.elevation = 60.0;
    let mut window = scene(&[
        (Arc::new(ground(12.0, &red)), vec![Mat4::IDENTITY]),
        (Arc::new(ground(4.0, &pane)), vec![Mat4::from_translation(Vec3::Y)]),
    ]);
    window.environment = bare.environment;
    for quality in [Quality::Auto, Quality::Smooth] {
        renderer.set_quality(quality);
        let open = mean(&mut renderer, &bare);
        // Upload only a material change between the solid ceiling and a clear
        // pane. A cached shadow of the old ceiling must not survive the edit.
        let update = |renderer: &mut Renderer, world: &mut Scene, transmission, ior| {
            let glass = Material {
                transmission,
                ior,
                ..pane.clone()
            };
            world.materials.insert(pane.name.clone(), Arc::new(glass));
            mean(renderer, world)
        };
        let solid = update(&mut renderer, &mut window, 0.0, 1.0);
        let clear = update(&mut renderer, &mut window, 1.0, 1.0);
        let glazed = update(&mut renderer, &mut window, 1.0, 1.52);
        assert!(open.x > 0.5 && open.x > open.z * 1.5, "{quality:?} red floor {open}");
        assert!((open - clear).length() < 0.02, "{quality:?} open {open}, clear {clear}");
        assert!(solid.z > glazed.z + 0.1, "{quality:?} solid {solid}, glass {glazed}");
        assert!(
            glazed.z > clear.z + 0.03 && glazed.x > 0.5,
            "{quality:?} clear {clear}, glass {glazed}"
        );
    }
}

#[test]
fn leaves_take_backlight_from_local_lamps() {
    let Some(mut renderer) = common::renderer(SIDE, SIDE) else {
        return;
    };
    let leaf = Material {
        base_color: Vec3::splat(0.5),
        subsurface_color: Vec3::new(0.08, 1.0, 0.06),
        double_sided: true,
        ..Material::named("leaf")
    };
    let mut world = card(&leaf, Vec3::ZERO);
    world.lights.push(Light {
        name: "underneath".into(),
        kind: LightKind::Point {
            position: Vec3::NEG_Y,
            radius: 0.02,
        },
        color: Vec3::ONE,
        intensity: 4.0,
    });
    let opaque = mean(&mut renderer, &world);
    world.materials.insert(
        leaf.name.clone(),
        Arc::new(Material {
            subsurface: 0.6,
            ..leaf
        }),
    );
    let lit = mean(&mut renderer, &world);
    assert!(opaque.max_element() < 0.05, "opaque {opaque}");
    assert!(lit.y > 0.4 && lit.y > 1.5 * lit.x.max(lit.z), "transmitted {lit}");
}

#[test]
fn distant_patterns_filter_to_their_area_while_the_camera_moves() {
    let Some(mut renderer) = common::renderer(SIDE, SIDE) else {
        return;
    };
    renderer.set_quality(Quality::Smooth); // No temporal averaging to hide aliasing.
    let white = Material {
        base_color: Vec3::ONE,
        ior: 1.0,
        ..Material::named("card")
    };
    for (pattern, area) in [
        (Pattern::Checker { size: 0.001 }, 0.5),
        (
            Pattern::Stripes {
                direction: Vec3::X,
                width: 0.001,
                duty: 0.2,
            },
            0.2,
        ),
    ] {
        let printed = Material {
            base_color: Vec3::ZERO,
            pattern: Some(PatternLayer {
                pattern,
                space: PatternSpace::Object,
                color: Vec3::ONE,
                roughness: 0.5,
                bump: 0.001,
            }),
            ..white.clone()
        };
        let reference = Material {
            base_color: Vec3::splat(area),
            ..white.clone()
        };
        let expected = mean(&mut renderer, &card(&reference, Vec3::ONE));
        assert!(expected.min_element() > 0.3);
        let world = card(&printed, Vec3::ONE);
        for shift in [0.0, 0.00035] {
            for pixel in sample(&mut renderer, &world, shift) {
                assert!((pixel - expected).length() < 0.02, "{pattern:?} {pixel} vs {expected}");
            }
        }
    }
}

#[test]
fn an_ideal_rough_metal_conserves_energy_in_a_white_furnace() {
    let Some(mut renderer) = common::renderer(SIDE, SIDE) else {
        return;
    };
    let mut metal = Material {
        base_color: Vec3::ONE,
        metallic: 1.0,
        roughness: 0.04,
        ..Material::named("metal")
    };
    let light = Vec3::splat(0.4);
    let mirror = mean(&mut renderer, &card(&metal, light));
    metal.roughness = 1.0;
    let rough = mean(&mut renderer, &card(&metal, light));
    assert!(mirror.min_element() > 0.45);
    assert!((mirror - rough).length() < 0.02, "mirror {mirror}, rough {rough}");
}

#[test]
fn a_pan_reveals_the_blue_card_beside_a_one_pixel_red_line_without_a_red_trail() {
    let Some(mut renderer) = common::renderer(SIDE, SIDE) else {
        return;
    };
    let red = Material {
        base_color: Vec3::ZERO,
        emission: Vec3::X * 0.6,
        ..Material::named("red")
    };
    let blue = Material {
        base_color: Vec3::ZERO,
        emission: Vec3::Z * 0.6,
        ..Material::named("blue")
    };
    // At 16 pixels per metre the pan moves the floor four pixels and the
    // foreground card eight. The red stripe just behind it is one pixel wide.
    let cover = Mat4::from_translation(Vec3::new(-0.5, 1.0, 0.0));
    let stripe_at = Mat4::from_translation(Vec3::new(-1.5 / 16.0, 0.001, 0.0));
    let stripe = stripe_at * Mat4::from_scale(Vec3::new(1.0 / 16.0, 1.0, 1.0));
    let mut world = scene(&[
        (Arc::new(ground(6.0, &blue)), vec![Mat4::IDENTITY]),
        (Arc::new(ground(1.0, &red)), vec![cover, stripe]),
    ]);
    world.environment.sky = Sky::Uniform { color: Vec3::ZERO };
    world.environment.sun.intensity = 0.0;
    renderer.set_quality(Quality::Auto);
    renderer.set_auto_exposure(false);
    renderer.set_scene(&world).unwrap();
    let camera = |x| Camera {
        position: Vec3::new(x, 2.0, 0.0),
        target: Vec3::new(x, 0.0, 0.0),
        up: Vec3::NEG_Z,
        fov: 90.0,
        ..Default::default()
    };
    let blue_minus_red = |image: &[u8], x: usize| {
        let i = (32 * SIDE as usize + x) * 4;
        i32::from(image[i + 2]) - i32::from(image[i])
    };
    renderer.render(&camera(0.0), 0.0).unwrap();
    let first = pollster::block_on(renderer.read_rgba8()).unwrap();
    assert!(blue_minus_red(&first, 29) < -40);
    renderer.render(&camera(0.25), 0.0).unwrap();
    let moved = pollster::block_on(renderer.read_rgba8()).unwrap();
    // Both colours occur in the 3x3 neighbourhood. A colour range alone
    // would accept the previous foreground at the newly exposed pixel.
    let floor = blue_minus_red(&moved, 36);
    let edge = blue_minus_red(&moved, 25);
    let line = blue_minus_red(&moved, 26);
    assert!(floor > 40 && edge > floor / 2 && line < -20, "{floor} {edge} {line}");
    assert_eq!(renderer.stats().accumulated, 0);
    renderer.render(&camera(0.25), 0.0).unwrap();
    assert_eq!(renderer.stats().accumulated, 1);
}
