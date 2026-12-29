//! Whole-renderer checks against answers known in closed form.

use std::sync::Arc;
use wurld_core::{Camera, Environment, Geometry, Mat4, Material, Scene, Sky, Sun, Vec3, names};
use wurld_render::{Frame, RenderSettings, render_frame};

/// One true sphere: a point with a radius.
fn ball(radius: f32, material: Material) -> Geometry {
    let mut geo = Geometry::new();
    geo.add_point(Vec3::ZERO);
    geo.points_mut().set("pscale", vec![radius]).unwrap();
    geo.attribs_mut(wurld_core::AttribClass::Detail)
        .set_constant_str(names::MATERIAL, &material.name);
    geo.materials.insert(material.name.clone(), Arc::new(material));
    geo
}

fn floor(size: f32, material: Material) -> Geometry {
    let mut geo = Geometry::new();
    for (x, z) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)] {
        geo.add_point(Vec3::new(x * size, 0.0, z * size));
    }
    geo.add_polygon(&[0, 1, 2, 3]);
    geo.compute_normals();
    geo.prims_mut().set_constant_str(names::MATERIAL, &material.name);
    geo.materials.insert(material.name.clone(), Arc::new(material));
    geo
}

/// Light from everywhere at radiance 1 and no sun.
fn furnace() -> Environment {
    Environment {
        sun: Sun {
            intensity: 0.0,
            ..Default::default()
        },
        sky: Sky::Uniform { color: Vec3::ONE },
        sky_intensity: 1.0,
        ..Default::default()
    }
}

fn looking_at_origin(distance: f32) -> Camera {
    Camera {
        position: Vec3::new(0.0, 0.0, distance),
        target: Vec3::ZERO,
        fov: 30.0,
        ..Default::default()
    }
}

fn settings(size: u32, samples: u32) -> RenderSettings {
    RenderSettings {
        width: size,
        height: size,
        samples,
        max_bounces: 64,
        clamp: 0.0,
        ..Default::default()
    }
}

fn scene(root: Geometry, environment: Environment, camera: Camera) -> Scene {
    let mut scene = Scene::new(Arc::new(root)).unwrap();
    scene.environment = environment;
    scene.cameras.push(camera);
    scene
}

/// Mean and largest value of the red channel over pixels that show object `id`.
fn over_object(frame: &Frame, object: impl Fn(i32) -> bool) -> (f32, f32, usize) {
    let (mut sum, mut peak, mut count) = (0.0f64, 0.0f32, 0usize);
    for (pixel, &id) in frame.beauty.pixels.iter().zip(&frame.object_id) {
        if object(id) {
            sum += pixel[0] as f64;
            peak = peak.max(pixel[0]);
            count += 1;
        }
    }
    ((sum / count.max(1) as f64) as f32, peak, count)
}

#[test]
fn white_furnace_returns_what_it_is_given() {
    // A white diffuse ball in light of radiance 1 from all sides must look exactly as bright as
    // the light: it neither makes energy nor (being white) loses any.
    let cases = [
        (
            "diffuse",
            Material {
                base_color: Vec3::ONE,
                roughness: 1.0,
                ior: 1.0001,
                ..Material::named("m")
            },
            0.985,
            1.01,
        ),
        // Under a clear coat a little is lost where the coat's own bounces are not followed.
        (
            "coated",
            Material {
                base_color: Vec3::ONE,
                roughness: 1.0,
                ..Material::named("m")
            },
            0.92,
            1.01,
        ),
        (
            "glossy",
            Material {
                base_color: Vec3::ONE,
                roughness: 0.35,
                ..Material::named("m")
            },
            0.9,
            1.01,
        ),
        (
            "mirror",
            Material {
                base_color: Vec3::ONE,
                metallic: 1.0,
                roughness: 0.0,
                ..Material::named("m")
            },
            0.99,
            1.01,
        ),
        // One bounce of rough metal loses the light that would bounce between facets.
        (
            "rough metal",
            Material {
                base_color: Vec3::ONE,
                metallic: 1.0,
                roughness: 0.6,
                ..Material::named("m")
            },
            0.8,
            1.01,
        ),
        (
            "glass",
            Material {
                base_color: Vec3::ONE,
                transmission: 1.0,
                roughness: 0.0,
                ior: 1.5,
                ..Material::named("m")
            },
            0.97,
            1.01,
        ),
        (
            "leaf",
            Material {
                base_color: Vec3::ONE,
                subsurface: 0.5,
                subsurface_color: Vec3::ONE,
                roughness: 0.8,
                ..Material::named("m")
            },
            0.9,
            1.01,
        ),
    ];
    for (name, material, low, high) in cases {
        let frame = render_frame(
            &scene(ball(1.0, material), furnace(), looking_at_origin(6.0)),
            &settings(48, 64),
        );
        let (mean, _, count) = over_object(&frame, |id| id >= 0);
        assert!(count > 300, "{name}: the ball covers {count} pixels");
        assert!(
            mean >= low && mean <= high,
            "{name}: mean radiance {mean} outside {low}..{high}"
        );
        // Around the ball the sky itself.
        assert!(
            (frame.beauty.pixels[0][0] - 1.0).abs() < 1e-4,
            "{name}: sky {:?}",
            frame.beauty.pixels[0]
        );
    }
}

#[test]
fn coloured_surfaces_never_return_more_than_they_get() {
    let material = Material {
        base_color: Vec3::new(0.5, 0.5, 0.5),
        roughness: 0.5,
        ..Material::named("m")
    };
    let frame = render_frame(
        &scene(ball(1.0, material), furnace(), looking_at_origin(6.0)),
        &settings(48, 64),
    );
    let (mean, peak, _) = over_object(&frame, |id| id >= 0);
    // Grey diffuse under a clear coat: well under 1 everywhere, and above the bare albedo's floor.
    assert!(peak <= 1.0 + 1e-3, "peak {peak}");
    assert!(mean > 0.4 && mean < 0.75, "mean {mean}");
}

#[test]
fn sunlit_white_ground_has_the_radiance_the_scale_promises() {
    // The contract: a white surface facing the full sun has radiance 1, so one tilted from it
    // has the sine of the sun's elevation.
    for (elevation, expected) in [(90.0f32, 1.0f32), (30.0, 0.5)] {
        let environment = Environment {
            sun: Sun {
                elevation,
                azimuth: 40.0,
                color: Vec3::ONE,
                intensity: 1.0,
                size: 0.5,
            },
            sky: Sky::Uniform { color: Vec3::ZERO },
            ..Default::default()
        };
        let white = Material {
            base_color: Vec3::ONE,
            roughness: 1.0,
            ior: 1.0001,
            ..Material::named("m")
        };
        let camera = Camera {
            position: Vec3::new(0.0, 5.0, 0.01),
            target: Vec3::ZERO,
            fov: 20.0,
            ..Default::default()
        };
        let frame = render_frame(&scene(floor(50.0, white), environment, camera), &settings(24, 32));
        let (mean, _, count) = over_object(&frame, |id| id >= 0);
        let missed: Vec<usize> = frame
            .object_id
            .iter()
            .enumerate()
            .filter(|(_, id)| **id < 0)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(count, 24 * 24, "missed {missed:?}");
        assert!(
            (mean - expected).abs() < 0.02,
            "elevation {elevation}: {mean} vs {expected}"
        );
    }
}

#[test]
fn a_sphere_lands_where_geometry_says() {
    let (radius, distance, size) = (1.0f32, 8.0f32, 128u32);
    let material = Material {
        base_color: Vec3::splat(0.5),
        ..Material::named("m")
    };
    let frame = render_frame(
        &scene(ball(radius, material), furnace(), looking_at_origin(distance)),
        &settings(size, 16),
    );
    // Depth at the middle is the distance to the near pole; the normal there faces the camera.
    let middle = (size / 2 * size + size / 2) as usize;
    assert!(
        (frame.depth[middle] - (distance - radius)).abs() < 0.01,
        "depth {}",
        frame.depth[middle]
    );
    let n = frame.normal.pixels[middle];
    assert!(n[2] > 0.99, "normal {n:?}");
    // The silhouette is a disc whose radius follows from the tangent cone of the sphere.
    let covered = frame.object_id.iter().filter(|&&id| id >= 0).count() as f32;
    let half_height = wurld_core::math::tan((15.0f32).to_radians());
    let tangent = radius / (distance * distance - radius * radius).sqrt();
    let on_screen = tangent / half_height * size as f32 / 2.0;
    let disc = std::f32::consts::PI * on_screen * on_screen;
    assert!((covered - disc).abs() / disc < 0.02, "covered {covered} of {disc}");
    // Depth away from the middle: the ray through a pixel a quarter-radius out.
    let x = size / 2 + (0.25 * tangent / half_height * size as f32 / 2.0) as u32;
    let depth = frame.depth[(size / 2 * size + x) as usize];
    assert!(depth > distance - radius && depth < distance - radius + 0.08, "{depth}");
    // Sky pixels have no depth.
    assert!(frame.depth[0].is_infinite());
}

#[test]
fn the_picture_does_not_depend_on_the_number_of_threads() {
    let mut root = floor(
        20.0,
        Material {
            base_color: Vec3::splat(0.6),
            ..Material::named("floor")
        },
    );
    let glass = Material {
        transmission: 1.0,
        roughness: 0.1,
        ..Material::named("glass")
    };
    let id = root.instances.add_prototype(Arc::new(ball(0.8, glass)));
    for i in 0..5 {
        root.instances
            .push(id, Mat4::from_translation(Vec3::new(i as f32 * 2.0 - 4.0, 0.8, 0.0)));
    }
    let mut environment = Environment::default();
    environment.fog.density = 0.02;
    environment.clouds.coverage = 0.4;
    let camera = Camera {
        position: Vec3::new(0.0, 2.0, 9.0),
        fstop: 2.0,
        ..Default::default()
    };
    let scene = scene(root, environment, camera);
    let settings = RenderSettings {
        width: 64,
        height: 40,
        samples: 8,
        shutter: 0.02,
        ..Default::default()
    };
    let with_threads = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| render_frame(&scene, &settings))
    };
    let (one, three) = (with_threads(1), with_threads(3));
    assert!(one.beauty.pixels.iter().any(|p| p[0] > 0.0));
    assert_eq!(one.beauty.pixels, three.beauty.pixels);
    assert_eq!(
        one.depth.iter().map(|d| d.to_bits()).collect::<Vec<_>>(),
        three.depth.iter().map(|d| d.to_bits()).collect::<Vec<_>>()
    );
    assert_eq!(one.object_id, three.object_id);
    // And a different seed gives a different (but close) picture.
    let other = render_frame(
        &scene,
        &RenderSettings {
            seed: 9,
            ..settings.clone()
        },
    );
    assert_ne!(one.beauty.pixels, other.beauty.pixels);
}

#[test]
fn auxiliary_images_describe_the_first_surface() {
    let red = Material {
        base_color: Vec3::new(0.8, 0.1, 0.1),
        ..Material::named("red")
    };
    let mut root = floor(
        20.0,
        Material {
            base_color: Vec3::splat(0.3),
            ..Material::named("floor")
        },
    );
    let mut moving = ball(1.0, red);
    moving
        .points_mut()
        .set(names::V, vec![Vec3::new(4.0, 0.0, 0.0)])
        .unwrap();
    let id = root.instances.add_prototype(Arc::new(moving));
    root.instances
        .push(id, Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)));
    let camera = Camera {
        position: Vec3::new(0.0, 1.0, 8.0),
        target: Vec3::new(0.0, 1.0, 0.0),
        fov: 40.0,
        ..Default::default()
    };
    let scene = scene(root, Environment::default(), camera);
    let frame = render_frame(
        &scene,
        &RenderSettings {
            width: 96,
            height: 96,
            samples: 8,
            shutter: 0.01,
            ..Default::default()
        },
    );
    let middle = 48 * 96 + 48;
    let a = frame.albedo.pixels[middle];
    assert!((a[0] - 0.8).abs() < 0.02 && (a[1] - 0.1).abs() < 0.02, "albedo {a:?}");
    let below = 90 * 96 + 48;
    assert!((frame.albedo.pixels[below][0] - 0.3).abs() < 0.02);
    assert!(frame.normal.pixels[below][1] > 0.99);
    assert_ne!(frame.object_id[middle], frame.object_id[below]);
    assert_ne!(frame.material_id[middle], frame.material_id[below]);
    // The ball moves right at 4 m/s; the floor is still. Motion is in pixels over the shutter.
    let m = frame.motion[middle];
    assert!(m[0] > 0.5 && m[0] < 0.9 && m[1].abs() < 0.05, "motion {m:?}");
    assert_eq!(frame.motion[below], [0.0, 0.0]);
}
