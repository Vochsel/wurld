//! The GPU path tracer against the CPU one: a small scene for each thing a scene can hold,
//! rendered by both with the same settings.
//!
//! The two draw the same sample sequences, so most of their noise is shared and the
//! tolerances can be far tighter than the noise of either picture. `apart` is the mean
//! absolute difference of the luminance of 4 by 4 pixel blocks over their mean, and of the
//! whole picture. Scenes that use plain random numbers (cloud and smoke tracking, the walk
//! under skin, shadow-ray roulette), which differ between the two, get more samples and a
//! looser bound. `WURLD_TEST_IMAGES=<dir>` writes each pair side by side, CPU on the left.

mod common;

use std::sync::{Arc, Mutex};
use wurld_core::material::PatternLayer;
use wurld_core::math::{cos, sin};
use wurld_core::{
    AttribClass, Camera, Clouds, Fibre, Fog, Geometry, Image, Light, LightKind, Mat4, Material, NoiseSpec, Pattern,
    PatternSpace, Scene, Sky, Vec2, Vec3, Volume, VolumeObject, WaterSurface, names,
};
use wurld_gpu::pt::{PathTracer, PtOptions, render_frame};
use wurld_render::comp::Grade;
use wurld_render::{Frame, RenderSettings};

const WIDTH: u32 = 48;
const HEIGHT: u32 = 32;

/// One tracer for every test: compiling the shader is most of the cost on a software adapter.
fn with_tracer(run: impl FnOnce(&mut PathTracer)) {
    static TRACER: Mutex<Option<Option<PathTracer>>> = Mutex::new(None);
    let mut slot = TRACER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tracer) = slot.get_or_insert_with(common::tracer) {
        run(tracer);
    }
}

fn luminance(p: &[f32; 4]) -> f64 {
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

/// Mean absolute difference of the luminance of blocks of pixels, over their mean.
fn apart(a: &Image, b: &Image, block: u32) -> f64 {
    let (mut difference, mut total) = (0.0, 0.0);
    for by in (0..a.height).step_by(block as usize) {
        for bx in (0..a.width).step_by(block as usize) {
            let (mut la, mut lb) = (0.0, 0.0);
            for y in by..(by + block).min(a.height) {
                for x in bx..(bx + block).min(a.width) {
                    let i = (y * a.width + x) as usize;
                    la += luminance(&a.pixels[i]);
                    lb += luminance(&b.pixels[i]);
                }
            }
            difference += f64::abs(la - lb);
            total += 0.5 * (la + lb);
        }
    }
    difference / f64::max(total, 1e-12)
}

fn save(name: &str, scene: &Scene, cpu: &Frame, gpu: &Frame) {
    let Some(dir) = std::env::var_os("WURLD_TEST_IMAGES") else {
        return;
    };
    let grade = Grade::still();
    let stops = grade.stops(&cpu.beauty, scene.environment.exposure);
    let (left, right) = (
        grade.apply(&cpu.beauty, stops, None, 0),
        grade.apply(&gpu.beauty, stops, None, 0),
    );
    let (w, h) = (cpu.width, cpu.height);
    let mut both = Image::new(w * 2, h);
    for y in 0..h {
        for x in 0..w {
            both.pixels[(y * w * 2 + x) as usize] = left.pixels[(y * w + x) as usize];
            both.pixels[(y * w * 2 + w + x) as usize] = right.pixels[(y * w + x) as usize];
        }
    }
    let path = std::path::Path::new(&dir).join(format!("pt-{name}.png"));
    std::fs::write(path, wurld_io::encode_png(&both).unwrap()).unwrap();
}

fn settings(samples: u32) -> RenderSettings {
    RenderSettings {
        width: WIDTH,
        height: HEIGHT,
        samples,
        no_clouds: true,
        ..Default::default()
    }
}

/// Renders with both, checks the pictures are within `blocks` and `whole` of each other and
/// that the auxiliary images agree, and returns the two frames.
fn check(name: &str, scene: &Scene, settings: &RenderSettings, blocks: f64, whole: f64) -> Option<(Frame, Frame)> {
    let mut frames = None;
    with_tracer(|tracer| {
        let (gpu, stats) = pollster::block_on(render_frame(tracer, scene, settings)).unwrap();
        let (cpu, cpu_stats) = wurld_render::render_frame_stats(scene, settings);
        assert_eq!(stats, cpu_stats, "{name}: both build the same scene");
        save(name, scene, &cpu, &gpu);
        let (b, w) = (
            apart(&cpu.beauty, &gpu.beauty, 4),
            apart(&cpu.beauty, &gpu.beauty, 1 << 20),
        );
        let count = cpu.depth.len();
        // Pixels whose first hit differs: a ray that grazes an edge can fall either way.
        let ids = cpu
            .object_id
            .iter()
            .zip(&gpu.object_id)
            .zip(cpu.material_id.iter().zip(&gpu.material_id))
            .filter(|((a, b), (c, d))| a != b || c != d)
            .count();
        let depth = cpu
            .depth
            .iter()
            .zip(&gpu.depth)
            .filter(|(a, b)| {
                a.is_finite() != b.is_finite() || (a.is_finite() && (*a - *b).abs() > 2e-3 * a.abs().max(1.0))
            })
            .count();
        let albedo = apart(&cpu.albedo, &gpu.albedo, 4);
        let normal: f64 = cpu
            .normal
            .pixels
            .iter()
            .zip(&gpu.normal.pixels)
            .map(|(a, b)| (0..3).map(|i| f64::abs((a[i] - b[i]) as f64)).sum::<f64>())
            .sum::<f64>()
            / count as f64;
        eprintln!(
            "{name}: beauty {b:.4} in blocks, {w:.4} whole; albedo {albedo:.4}, normal {normal:.4}; ids {ids}, depth {depth} of {count}"
        );
        assert!(b <= blocks, "{name}: blocks differ by {b:.4}, more than {blocks}");
        assert!(w <= whole, "{name}: the pictures differ by {w:.4}, more than {whole}");
        assert!(
            albedo <= 0.02 && normal <= 0.03,
            "{name}: albedo {albedo:.4}, normal {normal:.4}"
        );
        assert!(
            ids * 50 <= count && depth * 50 <= count,
            "{name}: ids {ids}, depth {depth} of {count}"
        );
        let mean = cpu.beauty.pixels.iter().map(luminance).sum::<f64>() / count as f64;
        assert!(mean > 1e-4, "{name}: the picture is not black ({mean})");
        frames = Some((cpu, gpu));
    });
    frames
}

fn named(name: &str, edit: impl FnOnce(&mut Material)) -> Material {
    let mut material = Material::named(name);
    edit(&mut material);
    material
}

/// A ball of radius 1 with smooth normals.
fn ball(material: &Material) -> Geometry {
    let (rings, around) = (10u32, 16u32);
    let mut geo = Geometry::new();
    for r in 0..=rings {
        let polar = std::f32::consts::PI * r as f32 / rings as f32;
        for a in 0..around {
            let turn = std::f32::consts::TAU * a as f32 / around as f32;
            geo.add_point(Vec3::new(sin(polar) * cos(turn), cos(polar), sin(polar) * sin(turn)));
        }
    }
    for r in 0..rings {
        for a in 0..around {
            let (i, j) = (r * around + a, r * around + (a + 1) % around);
            geo.add_polygon(&[i, j, j + around, i + around]);
        }
    }
    let normals = geo.positions().to_vec();
    geo.points_mut().set(names::N, normals).unwrap();
    common::assign(&mut geo, material);
    geo
}

fn at(x: f32, y: f32, z: f32, size: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(x, y, z)) * Mat4::from_scale(Vec3::splat(size))
}

fn look(scene: &mut Scene, position: Vec3, target: Vec3) {
    scene.cameras.push(Camera {
        position,
        target,
        ..Default::default()
    });
}

/// A floor with things on it, seen from the front.
fn stage(parts: Vec<(Geometry, Vec<Mat4>)>) -> Scene {
    let floor = common::ground(40.0, &named("floor", |m| m.base_color = Vec3::new(0.45, 0.42, 0.4)));
    let mut all = vec![(Arc::new(floor), vec![Mat4::IDENTITY])];
    all.extend(parts.into_iter().map(|(g, t)| (Arc::new(g), t)));
    let mut scene = common::scene(&all);
    look(&mut scene, Vec3::new(0.0, 2.2, 7.0), Vec3::new(0.0, 0.8, 0.0));
    scene
}

#[test]
fn every_lobe_of_a_surface() {
    let balls: Vec<(Geometry, Vec<Mat4>)> = [
        named("matt", |m| m.base_color = Vec3::new(0.8, 0.3, 0.2)),
        named("metal", |m| {
            m.metallic = 1.0;
            m.roughness = 0.25;
            m.base_color = Vec3::new(0.9, 0.7, 0.3);
        }),
        named("glass", |m| {
            m.transmission = 1.0;
            m.roughness = 0.0;
            m.base_color = Vec3::new(0.8, 0.95, 0.9);
        }),
        named("frosted", |m| {
            m.transmission = 0.7;
            m.roughness = 0.4;
        }),
        named("coat", |m| {
            m.coat = 1.0;
            m.roughness = 0.7;
            m.base_color = Vec3::new(0.1, 0.2, 0.6);
        }),
        named("sheen", |m| {
            m.sheen = 0.8;
            m.roughness = 0.9;
            m.base_color = Vec3::new(0.3, 0.05, 0.3);
        }),
        named("lamp", |m| m.emission = Vec3::new(2.0, 1.2, 0.4)),
    ]
    .iter()
    .enumerate()
    .map(|(i, material)| (ball(material), vec![at(-3.6 + 1.2 * i as f32, 0.55, 0.0, 0.55)]))
    .collect();
    let scene = stage(balls);
    check("lobes", &scene, &settings(16), 0.03, 0.01);
}

#[test]
fn patterns_and_bump() {
    let layer = |pattern: Pattern, space: PatternSpace| {
        Some(PatternLayer {
            pattern,
            space,
            color: Vec3::new(0.08, 0.06, 0.05),
            roughness: 0.9,
            bump: 0.01,
        })
    };
    let patterns = [
        Pattern::Noise {
            noise: NoiseSpec {
                frequency: 4.0,
                ..Default::default()
            },
        },
        Pattern::Bricks {
            size: Vec3::new(0.4, 0.15, 0.2),
            mortar: 0.03,
        },
        Pattern::Wood {
            ring: 0.08,
            wobble: 0.5,
            seed: 2,
        },
        Pattern::Checker { size: 0.3 },
        Pattern::Pores { size: 0.12, seed: 4 },
    ];
    let mut parts: Vec<(Geometry, Vec<Mat4>)> = patterns
        .iter()
        .enumerate()
        .map(|(i, &pattern)| {
            let material = named(&format!("p{i}"), |m| {
                m.base_color = Vec3::new(0.8, 0.7, 0.5);
                m.pattern = layer(
                    pattern,
                    if i % 2 == 0 {
                        PatternSpace::Object
                    } else {
                        PatternSpace::World
                    },
                );
            });
            (ball(&material), vec![at(-3.2 + 1.6 * i as f32, 0.7, 0.0, 0.7)])
        })
        .collect();
    let slab = named("slab", |m| {
        m.pattern = layer(
            Pattern::Stripes {
                direction: Vec3::new(1.0, 0.0, 1.0),
                width: 0.5,
                duty: 0.4,
            },
            PatternSpace::World,
        )
    });
    parts.push((
        common::cube(Vec3::new(9.0, 0.1, 3.0), &slab),
        vec![at(0.0, 0.0, 2.5, 1.0)],
    ));
    check("patterns", &stage(parts), &settings(16), 0.03, 0.01);
}

#[test]
fn cutouts_thin_leaves_and_tints() {
    let lace = named("lace", |m| {
        m.alpha = 0.5;
        m.base_color = Vec3::new(0.9, 0.9, 0.2);
    });
    let leaf = named("leaf", |m| {
        m.subsurface = 0.6;
        m.subsurface_color = Vec3::new(0.6, 0.9, 0.2);
        m.base_color = Vec3::new(0.2, 0.5, 0.1);
        m.double_sided = true;
    });
    let upright = |x: f32| {
        Mat4::from_translation(Vec3::new(x, 1.0, 0.0))
            * Mat4::from_rotation_x(1.2)
            * Mat4::from_scale(Vec3::splat(0.08))
    };
    let mut scene = stage(vec![
        (common::ground(20.0, &lace), vec![upright(-1.5)]),
        (common::ground(20.0, &leaf), vec![upright(1.5)]),
        (
            ball(&Material::named("white")),
            vec![at(-1.5, 0.4, -1.5, 0.4), at(1.5, 0.4, -1.5, 0.4)],
        ),
    ]);
    // Tints and ids on the top-level instances.
    let root = Arc::make_mut(&mut scene.root);
    let count = root.instances.len();
    root.instances
        .attribs
        .set(
            names::CD,
            (0..count)
                .map(|i| Vec3::new(1.0, 1.0 - 0.1 * i as f32, 0.8))
                .collect::<Vec<_>>(),
        )
        .unwrap();
    root.instances
        .attribs
        .set(names::ID, (0..count as i32).map(|i| 100 + i).collect::<Vec<_>>())
        .unwrap();
    // Light from behind shows what passes through the leaf.
    scene.environment.sun.azimuth = 180.0;
    scene.environment.sun.elevation = 35.0;
    let (cpu, _) = check("cutouts", &scene, &settings(32), 0.05, 0.015).unwrap();
    assert!(cpu.object_id.iter().any(|&id| id >= 100), "ids come from the instances");
}

#[test]
fn local_lights() {
    let mut scene = stage(vec![
        (
            ball(&Material::named("white")),
            vec![at(-1.5, 0.6, 0.0, 0.6), at(1.5, 0.6, 0.0, 0.6)],
        ),
        (
            common::cube(Vec3::new(0.5, 1.6, 0.5), &Material::named("post")),
            vec![at(0.0, 0.0, 0.5, 1.0)],
        ),
    ]);
    scene.environment.sun.intensity = 0.0;
    scene.environment.sky = Sky::Uniform {
        color: Vec3::splat(0.01),
    };
    scene.lights = vec![
        Light {
            name: "bulb".into(),
            kind: LightKind::Point {
                position: Vec3::new(-2.5, 2.0, 1.5),
                radius: 0.2,
            },
            color: Vec3::new(1.0, 0.8, 0.6),
            intensity: 12.0,
        },
        Light {
            name: "spot".into(),
            kind: LightKind::Spot {
                position: Vec3::new(2.0, 3.5, 2.0),
                direction: Vec3::new(-0.2, -1.0, -0.5),
                cone: 50.0,
                blend: 0.3,
            },
            color: Vec3::new(0.6, 0.8, 1.0),
            intensity: 30.0,
        },
        Light {
            name: "panel".into(),
            kind: LightKind::Area {
                position: Vec3::new(0.0, 2.6, -2.0),
                u: Vec3::new(1.2, 0.0, 0.0),
                v: Vec3::new(0.0, -0.5, 0.3),
            },
            color: Vec3::ONE,
            intensity: 4.0,
        },
    ];
    check("lights", &scene, &settings(16), 0.03, 0.01);
}

#[test]
fn depth_of_field_and_motion_blur() {
    let mut mover = ball(&named("red", |m| m.base_color = Vec3::new(0.8, 0.1, 0.1)));
    let count = mover.num_points();
    mover
        .points_mut()
        .set(names::V, vec![Vec3::new(0.0, 6.0, 0.0); count])
        .unwrap();
    let mut scene = stage(vec![
        (mover, vec![at(-2.5, 0.6, 0.0, 0.5)]),
        (
            common::cube(Vec3::new(0.6, 1.2, 0.6), &Material::named("box")),
            vec![at(0.0, 0.0, 0.0, 1.0), at(2.5, 0.0, 0.0, 1.0)],
        ),
        (
            ball(&Material::named("far")),
            vec![at(1.0, 0.5, -9.0, 0.5), at(-1.0, 0.3, 4.5, 0.3)],
        ),
    ]);
    // The second box slides and the third spins.
    let root = Arc::make_mut(&mut scene.root);
    let n = root.instances.len();
    let mut v = vec![Vec3::ZERO; n];
    let mut w = vec![Vec3::ZERO; n];
    v[2] = Vec3::new(8.0, 0.0, 0.0);
    w[3] = Vec3::new(0.0, 20.0, 0.0);
    root.instances.attribs.set(names::V, v).unwrap();
    root.instances.attribs.set(names::W, w).unwrap();
    scene.cameras[0].fstop = 0.2;
    scene.cameras[0].focus = 7.0;
    let mut shot = settings(32);
    shot.shutter = 0.04;
    let mut end = scene.cameras[0].clone();
    end.position.x += 0.3;
    shot.camera_close = Some(end);
    let (cpu, gpu) = check("lens", &scene, &shot, 0.04, 0.01).unwrap();
    let moved =
        |f: &Frame| f.motion.iter().map(|m| (m[0].abs() + m[1].abs()) as f64).sum::<f64>() / f.motion.len() as f64;
    assert!(moved(&cpu) > 0.05, "things move on screen");
    assert!(
        (moved(&cpu) - moved(&gpu)).abs() < 0.02 * moved(&cpu),
        "{} vs {}",
        moved(&cpu),
        moved(&gpu)
    );
}

#[test]
fn nested_instances() {
    // A twig of leaves, on a branch of twigs, on trees: three levels, the middle one moving.
    let leaf = Arc::new(ball(&named("leafy", |m| m.base_color = Vec3::new(0.2, 0.6, 0.2))));
    let mut twig = Geometry::new();
    let id = twig.instances.add_prototype(leaf);
    twig.instances
        .extend((0..5).map(|i| (id, at(0.3 * i as f32, 0.1 * (i % 2) as f32, 0.0, 0.12))));
    let mut branch = common::cube(Vec3::new(0.1, 2.0, 0.1), &Material::named("bark"));
    let id = branch.instances.add_prototype(Arc::new(twig));
    branch.instances.extend((0..4).map(|i| {
        (
            id,
            Mat4::from_translation(Vec3::new(0.0, 0.6 + 0.4 * i as f32, 0.0)) * Mat4::from_rotation_y(1.7 * i as f32),
        )
    }));
    branch
        .instances
        .attribs
        .set(names::V, vec![Vec3::new(0.0, 0.0, 1.5); 4])
        .unwrap();
    branch
        .instances
        .attribs
        .set(names::W, vec![Vec3::new(0.0, 3.0, 0.0); 4])
        .unwrap();
    let trees = vec![at(-2.0, 0.0, 0.0, 1.0), at(0.0, 0.0, -1.0, 1.3), at(2.0, 0.0, 0.5, 0.8)];
    let scene = stage(vec![(branch, trees)]);
    let mut shot = settings(16);
    shot.shutter = 0.03;
    check("nested", &scene, &shot, 0.04, 0.01);
}

fn pond(scene: &mut Scene) {
    let mut surface = Geometry::new();
    surface.add_points([
        Vec3::new(-8.0, 0.25, -6.0),
        Vec3::new(-8.0, 0.25, 6.0),
        Vec3::new(8.0, 0.25, 6.0),
        Vec3::new(8.0, 0.25, -6.0),
    ]);
    surface.add_polygon(&[0, 1, 2, 3]);
    scene.water.push(WaterSurface {
        name: "pond".into(),
        surface: Arc::new(surface),
        color: Vec3::new(0.05, 0.3, 0.35),
        clarity: 1.5,
        wave_height: 0.04,
        wave_length: 0.9,
        flow: Vec2::new(0.3, 0.1),
    });
}

#[test]
fn water_from_above_and_below() {
    let mut scene = stage(vec![
        (
            ball(&named("buoy", |m| m.base_color = Vec3::new(0.9, 0.4, 0.1))),
            vec![at(-1.5, 0.3, 0.0, 0.6), at(1.2, 0.0, 1.0, 0.5)],
        ),
        (
            common::cube(Vec3::new(0.5, 2.0, 0.5), &Material::named("pile")),
            vec![at(2.5, 0.0, -1.0, 1.0)],
        ),
    ]);
    pond(&mut scene);
    let (cpu, _) = check("water", &scene, &settings(32), 0.06, 0.015).unwrap();
    assert!(
        cpu.object_id.iter().any(|&id| id == -2),
        "the pond is seen first somewhere"
    );
    // From under the surface: the body of water is a medium the camera starts in.
    let mut under = scene.clone();
    under.cameras[0].position = Vec3::new(0.0, 0.12, 3.0);
    under.cameras[0].target = Vec3::new(0.0, 0.3, 0.0);
    check("underwater", &under, &settings(32), 0.08, 0.02);
}

#[test]
fn fog_thin_and_thick() {
    let parts = || {
        vec![
            (
                ball(&Material::named("white")),
                vec![at(-1.5, 0.6, 0.0, 0.6), at(2.0, 0.6, -6.0, 0.6)],
            ),
            (
                common::cube(Vec3::new(0.6, 3.0, 0.6), &Material::named("post")),
                vec![at(0.5, 0.0, -2.0, 1.0)],
            ),
        ]
    };
    let mut thin = stage(parts());
    thin.environment.fog = Fog {
        density: 0.01,
        base: 0.0,
        falloff: 8.0,
        color: Vec3::splat(0.9),
    };
    check("fog-thin", &thin, &settings(32), 0.04, 0.01);
    // Thick enough that paths scatter inside it, by chance.
    let mut thick = stage(parts());
    thick.environment.fog = Fog {
        density: 0.12,
        base: 0.0,
        falloff: 30.0,
        color: Vec3::splat(0.9),
    };
    check("fog-thick", &thick, &settings(64), 0.08, 0.02);
}

#[test]
fn clouds_and_their_shadow() {
    let mut scene = stage(vec![(ball(&Material::named("white")), vec![at(0.0, 0.6, 0.0, 0.6)])]);
    scene.environment.clouds = Clouds {
        coverage: 0.55,
        ..Default::default()
    };
    scene.cameras[0].target = Vec3::new(0.0, 3.2, 0.0);
    let mut shot = settings(16);
    shot.no_clouds = false;
    check("clouds", &scene, &shot, 0.05, 0.015);
}

#[test]
fn smoke_and_fire() {
    let mut scene = stage(vec![(ball(&Material::named("white")), vec![at(-2.0, 0.6, 0.0, 0.6)])]);
    let puff = |emission: Vec3, x: f32| VolumeObject {
        name: "puff".into(),
        volume: Arc::new(Volume::from_fn([12, 12, 12], Vec3::splat(-1.0), 2.0 / 12.0, |p| {
            (1.0 - p.length()).clamp(0.0, 1.0)
        })),
        transform: Mat4::from_translation(Vec3::new(x, 1.2, 0.0)),
        density: 4.0,
        albedo: Vec3::splat(0.7),
        emission,
    };
    scene.volumes = vec![puff(Vec3::ZERO, 0.3), puff(Vec3::new(3.0, 1.0, 0.2), 2.6)];
    check("smoke", &scene, &settings(64), 0.08, 0.02);
}

/// Strands standing in a clump, as polylines with a width.
fn clump(material: &Material, strands: u32) -> Geometry {
    let mut geo = Geometry::new();
    let mut widths = Vec::new();
    for s in 0..strands {
        let turn = s as f32 * 2.4;
        let reach = 0.5 * (s as f32 / strands as f32).sqrt();
        let foot = Vec3::new(reach * cos(turn), 0.0, reach * sin(turn));
        let first = geo.add_points((0..6).map(|k| {
            let t = k as f32 / 5.0;
            foot + Vec3::new(0.25 * t * t * cos(turn), 1.2 * t, 0.25 * t * t * sin(turn))
        }));
        geo.add_polyline(&(first..first + 6).collect::<Vec<_>>());
        widths.extend((0..6).map(|k| 0.03 * (1.0 - k as f32 / 6.0)));
    }
    geo.points_mut().set("width", widths).unwrap();
    common::assign(&mut geo, material);
    geo
}

#[test]
fn curves_hair_and_points() {
    let grass = named("grass", |m| m.base_color = Vec3::new(0.3, 0.6, 0.15));
    let hair = named("hair", |m| {
        m.fibre = Some(Fibre {
            melanin: 0.35,
            ..Default::default()
        })
    });
    // Bare points with a radius draw as spheres.
    let mut beads = Geometry::new();
    beads.add_points((0..12).map(|i| Vec3::new(-1.1 + 0.2 * i as f32, 0.15 + 0.05 * (i % 3) as f32, 1.5)));
    beads.points_mut().set(names::PSCALE, vec![0.09f32; 12]).unwrap();
    beads
        .points_mut()
        .set(
            names::CD,
            (0..12)
                .map(|i| Vec3::new(1.0, i as f32 / 12.0, 0.2))
                .collect::<Vec<_>>(),
        )
        .unwrap();
    let bead = Material::named("bead");
    beads
        .attribs_mut(AttribClass::Detail)
        .set_constant_str(names::MATERIAL, &bead.name);
    beads.materials.insert(bead.name.clone(), Arc::new(bead));
    let scene = stage(vec![
        (clump(&grass, 120), vec![at(-1.6, 0.0, 0.0, 1.0)]),
        (clump(&hair, 400), vec![at(1.6, 0.0, 0.0, 1.0)]),
        (beads, vec![Mat4::IDENTITY]),
    ]);
    check("curves", &scene, &settings(32), 0.06, 0.02);
}

#[test]
fn skin_and_shells() {
    let skin = named("skin", |m| {
        m.base_color = Vec3::new(0.8, 0.55, 0.45);
        m.scatter_radius = Vec3::new(0.25, 0.1, 0.06);
        m.roughness = 0.45;
    });
    let cornea = named("cornea", |m| {
        m.shell = true;
        m.ior = 1.38;
    });
    let scene = stage(vec![
        (ball(&skin), vec![at(-1.3, 0.8, 0.0, 0.8), at(1.3, 0.8, 0.0, 0.8)]),
        (ball(&cornea), vec![at(1.3, 0.8, 0.0, 0.9)]),
    ]);
    check("skin", &scene, &settings(64), 0.06, 0.02);
}

#[test]
fn a_scene_split_over_several_buffers() {
    // The same picture, bit for bit, whether the scene is one storage buffer or many.
    let scene = stage(vec![(ball(&Material::named("white")), vec![at(0.0, 0.7, 0.0, 0.7)])]);
    let shot = settings(4);
    let mut whole = None;
    with_tracer(|tracer| whole = Some(pollster::block_on(render_frame(tracer, &scene, &shot)).unwrap().0));
    let Some(whole) = whole else { return };
    let options = PtOptions {
        allow_software: true,
        page_bytes: 1 << 18,
        ..Default::default()
    };
    let mut tracer = pollster::block_on(PathTracer::new(options)).unwrap();
    let (split, _) = pollster::block_on(render_frame(&mut tracer, &scene, &shot)).unwrap();
    assert!(tracer.pages() >= 3, "{} pages", tracer.pages());
    assert_eq!(whole.beauty, split.beauty);
    assert_eq!(whole.object_id, split.object_id);
}

#[test]
fn progressive_steps_add_up() {
    // Eight samples in one go, or in steps of three, with a frame read in between.
    let scene = stage(vec![(ball(&Material::named("white")), vec![at(0.0, 0.7, 0.0, 0.7)])]);
    let shot = settings(8);
    with_tracer(|tracer| {
        let (once, _) = pollster::block_on(render_frame(tracer, &scene, &shot)).unwrap();
        tracer.set_scene(&scene, &shot).unwrap();
        tracer.step(3).unwrap();
        let early = pollster::block_on(tracer.read_beauty()).unwrap();
        tracer.step(3).unwrap();
        tracer.step(2).unwrap();
        assert_eq!(tracer.samples_done(), 8);
        let stepped = pollster::block_on(tracer.read_frame()).unwrap();
        assert!(apart(&once.beauty, &stepped.beauty, 1) < 1e-5);
        assert_eq!(once.depth, stepped.depth);
        assert!(
            apart(&once.beauty, &early, 4) > 1e-4,
            "three samples are noisier than eight"
        );
        // Another camera without building the scene again.
        let mut camera = scene.cameras[0].clone();
        camera.position.x += 3.0;
        assert!(tracer.set_camera(&camera));
        tracer.step(8).unwrap();
        let turned = pollster::block_on(tracer.read_frame()).unwrap();
        let direct = wurld_render::render_frame(
            &scene,
            &RenderSettings {
                camera: Some(camera),
                ..shot.clone()
            },
        );
        assert!(apart(&direct.beauty, &turned.beauty, 4) < 0.03);
    });
}
