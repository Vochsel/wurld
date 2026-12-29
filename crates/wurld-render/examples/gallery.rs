//! Renders a set of test scenes that exercise every feature of the renderer.
//!
//! ```sh
//! cargo run --release -p wurld-render --features parallel --example gallery -- out/gallery [name] [samples] [scale]
//! ```

use std::sync::Arc;
use std::time::Instant;
use wurld_core::math::{cos, sin};
use wurld_core::noise::{fbm, perlin3};
use wurld_core::{
    Camera, Clouds, Environment, Fog, Geometry, Light, LightKind, Mat4, Material, NoiseSpec, Pattern, Rng, Scene, Sky,
    Sun, Vec2, Vec3, Volume, VolumeObject, WaterSurface, names,
};
use wurld_render::comp::Grade;
use wurld_render::{DenoiseSettings, RenderSettings, denoise, render_frame_stats};

fn sphere(radius: f32, material: &str) -> Geometry {
    let (rings, sectors) = (24, 48);
    let mut geo = Geometry::new();
    let mut normals = Vec::new();
    for r in 0..=rings {
        let phi = std::f32::consts::PI * r as f32 / rings as f32;
        for s in 0..sectors {
            let theta = std::f32::consts::TAU * s as f32 / sectors as f32;
            let n = Vec3::new(sin(phi) * cos(theta), cos(phi), sin(phi) * sin(theta));
            normals.push(n);
            geo.add_point(n * radius + Vec3::Y * radius);
        }
    }
    for r in 0..rings {
        for s in 0..sectors {
            let (a, b) = (r * sectors + s, r * sectors + (s + 1) % sectors);
            geo.add_polygon(&[a, b, b + sectors, a + sectors]);
        }
    }
    geo.points_mut().set(names::N, normals).unwrap();
    geo.prims_mut().set_constant_str(names::MATERIAL, material);
    geo
}

/// A square of ground with a height function, facing up.
fn ground(size: f32, n: u32, material: &str, height: impl Fn(f32, f32) -> f32) -> Geometry {
    let mut geo = Geometry::new();
    for z in 0..=n {
        for x in 0..=n {
            let (px, pz) = ((x as f32 / n as f32 - 0.5) * size, (z as f32 / n as f32 - 0.5) * size);
            geo.add_point(Vec3::new(px, height(px, pz), pz));
        }
    }
    for z in 0..n {
        for x in 0..n {
            let a = z * (n + 1) + x;
            geo.add_polygon(&[a, a + n + 1, a + n + 2, a + 1]);
        }
    }
    geo.compute_normals();
    geo.prims_mut().set_constant_str(names::MATERIAL, material);
    geo
}

fn with_materials(mut geo: Geometry, materials: &[Material]) -> Geometry {
    for m in materials {
        geo.materials.insert(m.name.clone(), Arc::new(m.clone()));
    }
    geo
}

fn place(root: &mut Geometry, geo: Geometry, at: Vec3) {
    let id = root.instances.add_prototype(Arc::new(geo));
    root.instances.push(id, Mat4::from_translation(at));
}

fn clear_day(elevation: f32, azimuth: f32) -> Environment {
    Environment {
        sun: Sun {
            elevation,
            azimuth,
            ..Default::default()
        },
        sky: Sky::Physical {
            turbidity: 3.0,
            ground: Vec3::splat(0.25),
        },
        sky_intensity: 1.0,
        ..Default::default()
    }
}

fn materials_scene() -> (Scene, RenderSettings) {
    let mats = [
        Material {
            base_color: Vec3::splat(0.5),
            roughness: 0.6,
            pattern: Some(wurld_core::material::PatternLayer {
                pattern: Pattern::Checker { size: 0.5 },
                space: wurld_core::PatternSpace::World,
                color: Vec3::splat(0.18),
                roughness: 0.25,
                bump: 0.0,
            }),
            ..Material::named("floor")
        },
        Material {
            base_color: Vec3::new(0.8, 0.25, 0.2),
            roughness: 0.55,
            ..Material::named("clay")
        },
        Material {
            base_color: Vec3::new(1.0, 0.78, 0.34),
            metallic: 1.0,
            roughness: 0.3,
            ..Material::named("gold")
        },
        Material {
            base_color: Vec3::splat(0.95),
            metallic: 1.0,
            roughness: 0.03,
            ..Material::named("chrome")
        },
        Material {
            base_color: Vec3::new(0.9, 0.97, 1.0),
            transmission: 1.0,
            roughness: 0.0,
            ior: 1.5,
            ..Material::named("glass")
        },
        Material {
            base_color: Vec3::new(0.1, 0.3, 0.8),
            roughness: 0.08,
            ..Material::named("plastic")
        },
        Material {
            base_color: Vec3::new(0.55, 0.5, 0.45),
            roughness: 0.9,
            pattern: Some(wurld_core::material::PatternLayer {
                pattern: Pattern::Noise {
                    noise: NoiseSpec {
                        frequency: 9.0,
                        octaves: 4,
                        ..Default::default()
                    },
                },
                space: wurld_core::PatternSpace::Object,
                color: Vec3::new(0.25, 0.22, 0.2),
                roughness: 0.95,
                bump: 0.03,
            }),
            ..Material::named("stone")
        },
        Material {
            base_color: Vec3::splat(0.0),
            emission: Vec3::new(4.0, 2.2, 0.8),
            ..Material::named("lamp")
        },
        Material {
            base_color: Vec3::new(0.25, 0.5, 0.08),
            roughness: 0.5,
            subsurface: 0.6,
            subsurface_color: Vec3::new(0.8, 1.0, 0.3),
            double_sided: true,
            ..Material::named("leaf")
        },
    ];
    let mut root = with_materials(ground(40.0, 2, "floor", |_, _| 0.0), &mats);
    for (i, name) in ["clay", "gold", "chrome", "glass", "plastic", "stone"]
        .iter()
        .enumerate()
    {
        place(
            &mut root,
            with_materials(sphere(0.5, name), &mats),
            Vec3::new(i as f32 * 1.25 - 3.1, 0.0, 0.0),
        );
    }
    place(
        &mut root,
        with_materials(sphere(0.18, "lamp"), &mats),
        Vec3::new(-1.2, 0.0, 1.3),
    );
    // Leaves standing between the camera and the sun, to show light coming through.
    let mut leaf = Geometry::new();
    leaf.add_points([
        Vec3::new(-0.5, 0.0, 0.0),
        Vec3::new(0.5, 0.0, 0.0),
        Vec3::new(0.6, 1.3, 0.1),
        Vec3::new(-0.4, 1.3, 0.1),
    ]);
    leaf.add_polygon(&[0, 1, 2, 3]);
    leaf.prims_mut().set_constant_str(names::MATERIAL, "leaf");
    place(&mut root, with_materials(leaf, &mats), Vec3::new(2.2, 0.0, -1.8));
    let mut scene = Scene::new(Arc::new(root)).unwrap();
    scene.environment = clear_day(38.0, 310.0);
    scene.lights.push(Light {
        name: "panel".into(),
        kind: LightKind::Area {
            position: Vec3::new(-4.5, 2.0, 1.5),
            u: Vec3::new(0.0, 0.0, 0.6),
            v: Vec3::new(0.25, 0.7, 0.0),
        },
        color: Vec3::new(1.0, 0.6, 0.3),
        intensity: 6.0,
    });
    scene.cameras.push(Camera {
        position: Vec3::new(0.3, 1.5, 6.2),
        target: Vec3::new(0.0, 0.45, 0.0),
        fov: 38.0,
        fstop: 2.8,
        ..Default::default()
    });
    (scene, RenderSettings::default())
}

fn water_scene() -> (Scene, RenderSettings) {
    let bed = |x: f32, z: f32| {
        let d = (x * x + z * z).sqrt();
        let rim = 1.0 - (d / 14.0).min(1.0);
        let bowl = -2.2 * rim * rim;
        bowl + 0.5 * fbm(Vec3::new(x, 0.0, z) * 0.12, 3, 2.0, 0.5, |q, o| perlin3(q, 3 + o)) + 0.35 + (d / 40.0) * 2.0
    };
    let mats = [
        Material {
            base_color: Vec3::new(0.5, 0.44, 0.33),
            roughness: 0.9,
            pattern: Some(wurld_core::material::PatternLayer {
                pattern: Pattern::Noise {
                    noise: NoiseSpec {
                        frequency: 1.4,
                        octaves: 4,
                        ..Default::default()
                    },
                },
                space: wurld_core::PatternSpace::World,
                color: Vec3::new(0.3, 0.3, 0.2),
                roughness: 0.9,
                bump: 0.04,
            }),
            ..Material::named("shore")
        },
        Material {
            base_color: Vec3::new(0.42, 0.4, 0.38),
            roughness: 0.8,
            ..Material::named("rock")
        },
    ];
    let mut root = with_materials(ground(120.0, 160, "shore", bed), &mats);
    let mut rng = Rng::new(5);
    for _ in 0..40 {
        let (x, z) = (rng.range(-16.0, 16.0), rng.range(-16.0, 16.0));
        let r = rng.range(0.15, 0.7);
        let mut rock = sphere(r, "rock");
        rock.transform(&Mat4::from_scale(Vec3::new(1.0, 0.6, 1.2)));
        place(
            &mut root,
            with_materials(rock, &mats),
            Vec3::new(x, bed(x, z) - r * 0.3, z),
        );
    }
    let mut scene = Scene::new(Arc::new(root)).unwrap();
    scene.water.push(WaterSurface {
        name: "pond".into(),
        surface: Arc::new(ground(120.0, 1, "", |_, _| 0.0)),
        color: Vec3::new(0.08, 0.32, 0.3),
        clarity: 2.5,
        wave_height: 0.035,
        wave_length: 1.6,
        flow: Vec2::new(0.2, 0.1),
    });
    scene.environment = clear_day(22.0, 20.0);
    scene.environment.clouds = Clouds {
        coverage: 0.22,
        ..Default::default()
    };
    scene.cameras.push(Camera {
        position: Vec3::new(2.0, bed(2.0, 21.0) + 1.7, 21.0),
        target: Vec3::new(0.0, 0.0, 0.0),
        fov: 42.0,
        ..Default::default()
    });
    (scene, RenderSettings::default())
}

fn sky_scene() -> (Scene, RenderSettings) {
    let hills = |x: f32, z: f32| 60.0 * fbm(Vec3::new(x, 0.0, z) * 0.0012, 5, 2.0, 0.5, |q, o| perlin3(q, 9 + o)) - 8.0;
    let mats = [Material {
        base_color: Vec3::new(0.2, 0.33, 0.1),
        roughness: 0.9,
        ..Material::named("grass")
    }];
    let root = with_materials(ground(12_000.0, 300, "grass", hills), &mats);
    let mut scene = Scene::new(Arc::new(root)).unwrap();
    // For trying skies: `SKY=cover,elevation,azimuth`.
    let knobs: Vec<f32> = std::env::var("SKY")
        .unwrap_or_default()
        .split(',')
        .filter_map(|v| v.parse().ok())
        .collect();
    let knob = |i: usize, default: f32| knobs.get(i).copied().unwrap_or(default);
    scene.environment = clear_day(knob(1, 34.0), knob(2, 250.0));
    scene.environment.clouds = Clouds {
        coverage: knob(0, 0.45),
        ..Default::default()
    };
    scene.cameras.push(Camera {
        position: Vec3::new(0.0, hills(0.0, 0.0) + 30.0, 0.0),
        target: Vec3::new(-300.0, hills(0.0, 0.0) + 95.0, -1000.0),
        fov: 60.0,
        ..Default::default()
    });
    (scene, RenderSettings::default())
}

fn fog_scene() -> (Scene, RenderSettings) {
    let mats = [
        Material {
            base_color: Vec3::new(0.16, 0.2, 0.1),
            roughness: 0.95,
            ..Material::named("moss")
        },
        Material {
            base_color: Vec3::new(0.2, 0.14, 0.1),
            roughness: 0.9,
            ..Material::named("bark")
        },
        Material {
            base_color: Vec3::new(0.1, 0.25, 0.06),
            roughness: 0.6,
            subsurface: 0.4,
            double_sided: true,
            ..Material::named("canopy")
        },
    ];
    let mut root = with_materials(ground(200.0, 2, "moss", |_, _| 0.0), &mats);
    // Trunks as thick curves, with a broken canopy of cards overhead.
    let mut trunks = Geometry::new();
    let mut widths = Vec::new();
    let mut rng = Rng::new(11);
    let mut canopy = Geometry::new();
    for _ in 0..160 {
        let (x, z) = (rng.range(-45.0, 45.0), rng.range(-70.0, 12.0));
        if x.abs() < 2.5 && z > -30.0 {
            continue;
        }
        let h = rng.range(14.0, 22.0);
        let a = trunks.add_point(Vec3::new(x, 0.0, z));
        let b = trunks.add_point(Vec3::new(x + rng.range(-0.5, 0.5), h, z + rng.range(-0.5, 0.5)));
        trunks.add_polyline(&[a, b]);
        let w = rng.range(0.4, 0.9);
        widths.extend([w, w * 0.6]);
        for _ in 0..14 {
            let c = Vec3::new(
                x + rng.range(-5.0, 5.0),
                h + rng.range(-3.0, 2.0),
                z + rng.range(-5.0, 5.0),
            );
            let (u, v) = (
                rng.on_sphere() * rng.range(0.8, 2.2),
                rng.on_sphere() * rng.range(0.8, 2.2),
            );
            let first = canopy.add_points([c - u - v, c + u - v, c + u + v, c - u + v]);
            canopy.add_polygon(&[first, first + 1, first + 2, first + 3]);
        }
    }
    trunks.points_mut().set("width", widths).unwrap();
    trunks.prims_mut().set_constant_str(names::MATERIAL, "bark");
    canopy.prims_mut().set_constant_str(names::MATERIAL, "canopy");
    place(&mut root, with_materials(trunks, &mats), Vec3::ZERO);
    place(&mut root, with_materials(canopy, &mats), Vec3::ZERO);
    let mut scene = Scene::new(Arc::new(root)).unwrap();
    scene.environment = clear_day(32.0, 345.0);
    scene.environment.fog = Fog {
        density: 0.03,
        base: 0.0,
        falloff: 30.0,
        color: Vec3::splat(0.9),
    };
    scene.cameras.push(Camera {
        position: Vec3::new(0.0, 1.7, 14.0),
        target: Vec3::new(0.0, 5.0, -20.0),
        fov: 55.0,
        ..Default::default()
    });
    (
        scene,
        RenderSettings {
            max_volume_bounces: 6,
            ..Default::default()
        },
    )
}

fn smoke_scene() -> (Scene, RenderSettings) {
    let mats = [Material {
        base_color: Vec3::splat(0.35),
        roughness: 0.8,
        ..Material::named("slab")
    }];
    let root = with_materials(ground(60.0, 2, "slab", |_, _| 0.0), &mats);
    let mut scene = Scene::new(Arc::new(root)).unwrap();
    // A rising plume: a column that widens and breaks up with height.
    let plume = |hot: bool| {
        Volume::from_fn([48, 80, 48], Vec3::new(-3.0, 0.0, -3.0), 0.125, |p| {
            let h = p.y / 10.0;
            let lean = Vec3::new(h * h * 2.0, 0.0, 0.0);
            let q = p - lean;
            let radius = 0.35 + 1.9 * h;
            let d = Vec2::new(q.x, q.z).length() / radius;
            let noise = 0.5 + 0.5 * fbm(p * 0.9 - Vec3::Y * 0.4, 4, 2.1, 0.55, |q, o| perlin3(q, 21 + o));
            let body = (1.0 - d).max(0.0) * (noise * 2.2 - 0.45 - 0.5 * h);
            if hot {
                ((0.22 - h) * 6.0).clamp(0.0, 1.0) * body.max(0.0)
            } else {
                body.clamp(0.0, 1.0) * (1.0 - h * 0.8)
            }
        })
    };
    scene.volumes.push(VolumeObject {
        name: "smoke".into(),
        volume: Arc::new(plume(false)),
        transform: Mat4::IDENTITY,
        density: 5.0,
        albedo: Vec3::splat(0.75),
        emission: Vec3::ZERO,
    });
    scene.volumes.push(VolumeObject {
        name: "fire".into(),
        volume: Arc::new(plume(true)),
        transform: Mat4::IDENTITY,
        density: 2.0,
        albedo: Vec3::splat(0.1),
        emission: Vec3::new(14.0, 5.0, 0.8),
    });
    scene.environment = clear_day(8.0, 100.0);
    scene.lights.push(Light {
        name: "rim".into(),
        kind: LightKind::Spot {
            position: Vec3::new(-7.0, 6.0, -5.0),
            direction: Vec3::new(7.0, -2.0, 5.0),
            cone: 50.0,
            blend: 0.4,
        },
        color: Vec3::new(0.5, 0.7, 1.0),
        intensity: 300.0,
    });
    scene.cameras.push(Camera {
        position: Vec3::new(1.5, 2.2, 15.0),
        target: Vec3::new(1.2, 4.6, 0.0),
        fov: 44.0,
        ..Default::default()
    });
    (scene, RenderSettings::default())
}

fn motion_scene() -> (Scene, RenderSettings) {
    let mats = [
        Material {
            base_color: Vec3::splat(0.4),
            roughness: 0.7,
            ..Material::named("floor")
        },
        Material {
            base_color: Vec3::new(0.9, 0.5, 0.1),
            roughness: 0.4,
            ..Material::named("ball")
        },
        Material {
            base_color: Vec3::new(0.3, 0.55, 0.15),
            roughness: 0.5,
            ..Material::named("blade")
        },
        Material {
            base_color: Vec3::splat(0.9),
            metallic: 1.0,
            roughness: 0.2,
            ..Material::named("spark")
        },
        Material {
            base_color: Vec3::new(0.75, 0.12, 0.1),
            roughness: 0.35,
            double_sided: true,
            ..Material::named("vane")
        },
        Material {
            base_color: Vec3::new(0.16, 0.36, 0.08),
            roughness: 0.5,
            subsurface: 0.5,
            subsurface_color: Vec3::new(0.7, 1.0, 0.3),
            double_sided: true,
            ..Material::named("leaf")
        },
        Material {
            base_color: Vec3::splat(0.85),
            roughness: 0.5,
            pattern: Some(wurld_core::material::PatternLayer {
                pattern: Pattern::Checker { size: 0.22 },
                space: wurld_core::PatternSpace::Object,
                color: Vec3::new(0.08, 0.1, 0.3),
                roughness: 0.5,
                bump: 0.0,
            }),
            ..Material::named("check")
        },
    ];
    let mut root = with_materials(ground(80.0, 2, "floor", |_, _| 0.0), &mats);
    let mut rng = Rng::new(2);
    // Balls flying sideways at different speeds.
    let ball = Arc::new(with_materials(sphere(0.35, "ball"), &mats));
    let id = root.instances.add_prototype(ball);
    let mut velocities = Vec::new();
    for i in 0..5 {
        root.instances.push(
            id,
            Mat4::from_translation(Vec3::new(i as f32 * 1.4 - 2.8, 0.2 + 0.25 * i as f32, 0.0)),
        );
        velocities.push(Vec3::new(i as f32 * 6.0, 0.0, 0.0));
    }
    // A fan: four blades spinning about the hub, 25 radians a second.
    let mut blades = Geometry::new();
    for k in 0..4 {
        let a = std::f32::consts::FRAC_PI_2 * k as f32;
        let (along, across) = (Vec3::new(cos(a), sin(a), 0.0), Vec3::new(-sin(a), cos(a), 0.06));
        let i = blades.add_points([
            along * 0.08 - across * 0.05,
            along * 0.95 - across * 0.16,
            along * 0.95 + across * 0.16,
            along * 0.08 + across * 0.05,
        ]);
        blades.add_polygon(&[i, i + 1, i + 2, i + 3]);
    }
    blades.compute_normals();
    blades.prims_mut().set_constant_str(names::MATERIAL, "vane");
    let mut spins = vec![Vec3::ZERO; 5];
    let id = root.instances.add_prototype(Arc::new(with_materials(blades, &mats)));
    root.instances
        .push(id, Mat4::from_translation(Vec3::new(-3.3, 2.1, 0.0)));
    velocities.push(Vec3::ZERO);
    spins.push(Vec3::new(0.0, 0.0, 25.0));
    // A ball that rolls: it moves and turns at once, so its top smears and its foot stays sharp.
    let id = root
        .instances
        .add_prototype(Arc::new(with_materials(sphere(0.45, "check"), &mats)));
    root.instances
        .push(id, Mat4::from_translation(Vec3::new(2.2, 0.0, 1.6)));
    velocities.push(Vec3::new(5.0, 0.0, 0.0));
    spins.push(Vec3::new(0.0, 0.0, -5.0 / 0.45));
    // A sapling whipped by wind: the crown swings about its foot and every leaf flutters on it.
    let mut leaf = Geometry::new();
    leaf.add_points([
        Vec3::ZERO,
        Vec3::new(0.035, 0.0, 0.05),
        Vec3::new(0.0, 0.01, 0.12),
        Vec3::new(-0.035, 0.0, 0.05),
    ]);
    leaf.add_polygon(&[0, 1, 2, 3]);
    leaf.compute_normals();
    leaf.prims_mut().set_constant_str(names::MATERIAL, "leaf");
    let mut sapling = Geometry::new();
    let stem = sapling.add_points([Vec3::ZERO, Vec3::new(0.05, 0.9, 0.0), Vec3::new(0.0, 1.7, 0.03)]);
    sapling.add_polyline(&[stem, stem + 1, stem + 2]);
    sapling.points_mut().set("width", vec![0.07f32, 0.05, 0.02]).unwrap();
    sapling.prims_mut().set_constant_str(names::MATERIAL, "floor");
    let leaf = sapling.instances.add_prototype(Arc::new(with_materials(leaf, &mats)));
    let (mut flutter, mut drift) = (Vec::new(), Vec::new());
    for _ in 0..700 {
        let dir = Vec3::new(rng.range(-1.0, 1.0), rng.range(-0.6, 1.0), rng.range(-1.0, 1.0)).normalize_or_zero();
        let at = Vec3::new(0.0, 1.35, 0.0) + dir * rng.range(0.1, 0.55);
        sapling.instances.push(
            leaf,
            Mat4::from_translation(at)
                * Mat4::from_rotation_y(rng.range(0.0, std::f32::consts::TAU))
                * Mat4::from_rotation_x(rng.range(-0.9, 0.9)),
        );
        flutter.push(Vec3::new(
            rng.range(-30.0, 30.0),
            rng.range(-8.0, 8.0),
            rng.range(-8.0, 8.0),
        ));
        drift.push(Vec3::new(rng.range(-0.3, 0.3), rng.range(-0.3, 0.3), 0.0));
    }
    sapling.instances.attribs.set(names::W, flutter).unwrap();
    sapling.instances.attribs.set(names::V, drift).unwrap();
    let sapling = Arc::new(with_materials(sapling, &mats));
    let id = root.instances.add_prototype(sapling);
    // One still, one in the gale, side by side.
    root.instances
        .push(id, Mat4::from_translation(Vec3::new(-1.3, 0.0, 2.6)));
    velocities.push(Vec3::ZERO);
    spins.push(Vec3::ZERO);
    root.instances
        .push(id, Mat4::from_translation(Vec3::new(0.5, 0.0, 2.6)));
    velocities.push(Vec3::ZERO);
    spins.push(Vec3::new(0.0, 0.0, -4.0));
    root.instances.attribs.set(names::V, velocities).unwrap();
    root.instances.attribs.set(names::W, spins).unwrap();
    // Grass as curves and a spray of small spheres as points.
    let mut grass = Geometry::new();
    let mut widths = Vec::new();
    for _ in 0..6000 {
        let base = Vec3::new(rng.range(-8.0, 8.0), 0.0, rng.range(-3.0, 9.0));
        let lean = Vec3::new(rng.range(-0.12, 0.12), 0.0, rng.range(-0.12, 0.12));
        let h = rng.range(0.1, 0.32);
        let a = grass.add_points([base, base + lean * 0.4 + Vec3::Y * h * 0.6, base + lean + Vec3::Y * h]);
        grass.add_polyline(&[a, a + 1, a + 2]);
        widths.extend([0.012, 0.008, 0.001]);
    }
    grass.points_mut().set("width", widths).unwrap();
    grass.prims_mut().set_constant_str(names::MATERIAL, "blade");
    place(&mut root, with_materials(grass, &mats), Vec3::ZERO);
    let mut spray = Geometry::from_points(
        (0..400)
            .map(|_| Vec3::new(rng.range(-3.0, 3.0), rng.range(0.1, 2.5), rng.range(-2.0, 1.0)))
            .collect(),
    );
    spray
        .points_mut()
        .set(
            names::PSCALE,
            (0..400).map(|_| rng.range(0.015, 0.05)).collect::<Vec<f32>>(),
        )
        .unwrap();
    spray
        .points_mut()
        .set(
            names::V,
            (0..400)
                .map(|_| Vec3::new(0.0, rng.range(-6.0, -1.0), 0.0))
                .collect::<Vec<Vec3>>(),
        )
        .unwrap();
    spray
        .attribs_mut(wurld_core::AttribClass::Detail)
        .set_constant_str(names::MATERIAL, "spark");
    place(&mut root, with_materials(spray, &mats), Vec3::ZERO);
    let mut scene = Scene::new(Arc::new(root)).unwrap();
    scene.environment = clear_day(30.0, 240.0);
    scene.cameras.push(Camera {
        position: Vec3::new(0.0, 0.9, 6.5),
        target: Vec3::new(0.0, 0.7, 0.0),
        fov: 45.0,
        fstop: 1.4,
        ..Default::default()
    });
    (
        scene,
        RenderSettings {
            shutter: 1.0 / 48.0,
            ..Default::default()
        },
    )
}

fn forest_scene() -> (Scene, RenderSettings) {
    // 100,000 trees, each a trunk with 300 instanced leaves: three levels of instancing.
    let mats = [
        Material {
            base_color: Vec3::new(0.13, 0.3, 0.07),
            roughness: 0.5,
            subsurface: 0.5,
            subsurface_color: Vec3::new(0.7, 1.0, 0.3),
            double_sided: true,
            ..Material::named("leaf")
        },
        Material {
            base_color: Vec3::new(0.25, 0.18, 0.12),
            roughness: 0.9,
            ..Material::named("bark")
        },
        Material {
            base_color: Vec3::new(0.25, 0.3, 0.12),
            roughness: 0.95,
            ..Material::named("soil")
        },
    ];
    let mut leaf = Geometry::new();
    leaf.add_points([
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.09, 0.0, 0.12),
        Vec3::new(0.0, 0.03, 0.3),
        Vec3::new(-0.09, 0.0, 0.12),
    ]);
    leaf.add_polygon(&[0, 1, 2, 3]);
    leaf.prims_mut().set_constant_str(names::MATERIAL, "leaf");
    let leaf = Arc::new(with_materials(leaf, &mats));
    let mut rng = Rng::new(1);
    let mut variants = Vec::new();
    for _ in 0..4 {
        let mut tree = Geometry::new();
        let h = rng.range(5.0, 9.0);
        let a = tree.add_points([Vec3::ZERO, Vec3::Y * h]);
        tree.add_polyline(&[a, a + 1]);
        tree.points_mut().set("width", vec![0.45f32, 0.12]).unwrap();
        tree.prims_mut().set_constant_str(names::MATERIAL, "bark");
        let id = tree.instances.add_prototype(leaf.clone());
        for _ in 0..300 {
            let c = Vec3::Y * (h * rng.range(0.55, 1.0)) + rng.on_sphere() * rng.range(0.2, 0.3 * h);
            let turn = glam::Quat::from_euler(
                glam::EulerRot::XYZ,
                rng.range(-1.0, 1.0),
                rng.range(0.0, std::f32::consts::TAU),
                rng.range(-1.0, 1.0),
            );
            tree.instances.push(
                id,
                Mat4::from_scale_rotation_translation(Vec3::splat(rng.range(2.0, 4.0)), turn, c),
            );
        }
        variants.push(Arc::new(with_materials(tree, &mats)));
    }
    let hills = |x: f32, z: f32| 40.0 * fbm(Vec3::new(x, 0.0, z) * 0.002, 4, 2.0, 0.5, |q, o| perlin3(q, 4 + o));
    let mut root = with_materials(ground(4000.0, 200, "soil", hills), &mats);
    let ids: Vec<u32> = variants
        .iter()
        .map(|v| root.instances.add_prototype(v.clone()))
        .collect();
    let mut tints = Vec::new();
    for i in 0..100_000 {
        let (x, z) = (rng.range(-1900.0, 1900.0), rng.range(-1900.0, 1900.0));
        let s = rng.range(0.7, 1.5);
        root.instances.push(
            ids[i % 4],
            Mat4::from_scale_rotation_translation(
                Vec3::splat(s),
                glam::Quat::from_rotation_y(rng.range(0.0, std::f32::consts::TAU)),
                Vec3::new(x, hills(x, z), z),
            ),
        );
        tints.push(Vec3::new(rng.range(0.7, 1.2), rng.range(0.8, 1.1), rng.range(0.6, 1.0)));
    }
    root.instances.attribs.set(names::CD, tints).unwrap();
    let mut scene = Scene::new(Arc::new(root)).unwrap();
    scene.environment = clear_day(22.0, 290.0);
    scene.cameras.push(Camera {
        position: Vec3::new(0.0, hills(0.0, 60.0) + 14.0, 60.0),
        target: Vec3::new(-40.0, hills(0.0, 0.0) + 2.0, -200.0),
        fov: 50.0,
        ..Default::default()
    });
    (scene, RenderSettings::default())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).cloned().unwrap_or_else(|| "gallery".to_owned());
    let only = args.get(2).cloned().unwrap_or_default();
    let samples: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(64);
    std::fs::create_dir_all(&out).unwrap();
    type Build = fn() -> (Scene, RenderSettings);
    let scenes: [(&str, Build); 7] = [
        ("materials", materials_scene),
        ("water", water_scene),
        ("sky", sky_scene),
        ("fog", fog_scene),
        ("smoke", smoke_scene),
        ("motion", motion_scene),
        ("forest", forest_scene),
    ];
    for (name, build) in scenes {
        if !only.is_empty() && only != "all" && only != name {
            continue;
        }
        let start = Instant::now();
        let (scene, mut settings) = build();
        let built = start.elapsed().as_secs_f64();
        settings.samples = samples;
        if let Some(scale) = args.get(4).and_then(|s| s.parse::<f32>().ok()) {
            settings.width = (settings.width as f32 * scale) as u32;
            settings.height = (settings.height as f32 * scale) as u32;
        }
        let start = Instant::now();
        let (mut frame, stats) = render_frame_stats(&scene, &settings);
        let rendered = start.elapsed().as_secs_f64();
        if args.get(5).is_none_or(|a| a != "noisy") {
            denoise(&mut frame, &DenoiseSettings::default());
        }
        let grade = Grade::still();
        let picture = grade.apply(
            &frame.beauty,
            grade.stops(&frame.beauty, scene.environment.exposure),
            None,
            0,
        );
        let path = format!("{out}/{name}.png");
        std::fs::write(&path, wurld_io::encode_png(&picture).unwrap()).unwrap();
        println!(
            "{path}: scene {built:.2} s, render {rendered:.2} s at {samples} spp ({} triangles, {} instances, {} objects)",
            stats.triangles, stats.instances, stats.objects
        );
    }
}
