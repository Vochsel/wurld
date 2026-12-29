//! The WGSL port of the procedural patterns must match `Pattern::eval`.

mod common;

use wurld_core::{NoiseKind, NoiseSpec, Pattern, Rng, TilePlane, Vec2, Vec3};

#[test]
fn wgsl_patterns_match_the_cpu() {
    let Some(renderer) = common::renderer(64, 64) else {
        return;
    };
    let noise = |kind, octaves, ridged| Pattern::Noise {
        noise: NoiseSpec {
            kind,
            seed: 11,
            frequency: 1.7,
            octaves,
            lacunarity: 2.1,
            gain: 0.45,
            ridged,
        },
    };
    let patterns = [
        noise(NoiseKind::Value, 1, false),
        noise(NoiseKind::Perlin, 4, false),
        noise(NoiseKind::Simplex, 3, true),
        noise(NoiseKind::Worley, 2, false),
        Pattern::Bricks {
            size: Vec3::new(0.23, 0.076, 0.11),
            mortar: 0.01,
        },
        Pattern::Wood {
            ring: 0.02,
            wobble: 0.5,
            seed: 3,
        },
        Pattern::Grain {
            scale: 0.01,
            stretch: 20.0,
            seed: 5,
        },
        Pattern::Checker { size: 0.5 },
        Pattern::Pores { size: 0.4, seed: 9 },
        Pattern::Stripes {
            direction: Vec3::new(1.0, 0.0, 1.0),
            width: 0.3,
            duty: 0.4,
        },
        Pattern::Tiles {
            plane: TilePlane::Zy,
            size: Vec2::new(0.23, 0.076),
            gap: 0.012,
            bond: 0.5,
            variation: 0.6,
            seed: 9,
        },
        Pattern::Tiles {
            plane: TilePlane::Xz,
            size: Vec2::new(1.8, 0.13),
            gap: 0.006,
            bond: 0.37,
            variation: 1.0,
            seed: 2,
        },
    ];
    let mut rng = Rng::new(7);
    let positions: Vec<Vec3> = (0..6000)
        .map(|_| Vec3::new(rng.range(-6.0, 6.0), rng.range(-6.0, 6.0), rng.range(-6.0, 6.0)))
        .collect();
    for pattern in patterns {
        let gpu = pollster::block_on(renderer.eval_pattern(&pattern, &positions)).unwrap();
        assert_eq!(gpu.len(), positions.len());
        let (mut worst, mut compared, mut sum) = (0.0f32, 0, 0.0);
        for (&p, &g) in positions.iter().zip(&gpu) {
            let cpu = pattern.eval(p);
            // Patterns with hard edges may land on either side of an edge; skip points within a hair of one.
            let steady = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ONE].iter().all(|&d| {
                (pattern.eval(p + d * 2e-4) - cpu).abs() < 0.02 && (pattern.eval(p - d * 2e-4) - cpu).abs() < 0.02
            });
            if !steady {
                continue;
            }
            worst = worst.max((cpu - g).abs());
            compared += 1;
            sum += g;
        }
        assert!(
            compared > positions.len() / 2,
            "{pattern:?}: only {compared} steady points"
        );
        assert!(worst < 5e-3, "{pattern:?}: the GPU differs from the CPU by {worst}");
        let mean = sum / compared as f32;
        assert!((0.02..0.98).contains(&mean), "{pattern:?}: mean {mean}");
    }
}
