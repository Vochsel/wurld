//! What furnishes a bar and a street: stools, tables, a counter, a booth,
//! lamps, bottles and glasses, a power pole, a shop awning, and cars with
//! real panels, wheel arches and glass. Each stands on y = 0 about the
//! origin and faces +Z.

use super::joinery::{Kit, Run, v3};
use std::f32::consts::{PI, TAU};
use wurld_core::math::{cos, pow, sin, smoothstep};
use wurld_core::{TilePlane, Vec2, Vec3, hash};
use wurld_graph::{NodeDef, ParamDef, Registry};

pub const KINDS: [&str; 13] = [
    "bar_stool",
    "bar_table",
    "long_table",
    "bar_counter",
    "booth",
    "armchair",
    "pendant_lamp",
    "bottle",
    "pint_glass",
    "candle",
    "beer_taps",
    "power_pole",
    "awning",
];

/// A solid of revolution about the vertical through `at`: rings of (radius, height).
fn lathe(kit: &mut Kit, at: Vec3, profile: &[(f32, f32)], sides: usize, spec: &str) {
    kit.ink(spec, TilePlane::Xy);
    for (i, w) in profile.windows(2).enumerate() {
        let caps = i == 0 || i + 2 == profile.len();
        if (w[1].1 - w[0].1).abs() < 1e-5 {
            // A flat ring: a disc between two radii, which a cylinder cannot be.
            let (r0, r1, y) = (w[0].0, w[1].0, w[0].1);
            for k in 0..sides {
                let (a0, a1) = (k as f32 / sides as f32 * TAU, (k + 1) as f32 / sides as f32 * TAU);
                let p = |r: f32, a: f32| at + Vec3::new(r * cos(a), y, -r * sin(a));
                if r1 > r0 {
                    kit.mesh.quad_p(p(r0, a0), p(r0, a1), p(r1, a1), p(r1, a0));
                } else {
                    kit.mesh.quad_p(p(r0, a1), p(r0, a0), p(r1, a0), p(r1, a1));
                }
            }
        } else {
            kit.mesh.cylinder(
                at + Vec3::Y * w[0].1,
                at + Vec3::Y * w[1].1,
                w[0].0,
                w[1].0,
                sides,
                caps,
            );
        }
    }
}

/// A box by centre and size.
fn boxed(kit: &mut Kit, centre: Vec3, size: Vec3, spec: &str) {
    kit.ink(spec, TilePlane::Xy);
    kit.mesh.cuboid(centre - size * 0.5, centre + size * 0.5);
}

/// A ring of round bar, lying flat.
fn hoop(kit: &mut Kit, centre: Vec3, radius: f32, bar: f32, spec: &str) {
    kit.ink(spec, TilePlane::Xy);
    let n = 20;
    let path: Vec<Vec3> = (0..=n)
        .map(|k| {
            centre
                + Vec3::new(
                    cos(k as f32 / n as f32 * TAU) * radius,
                    0.0,
                    sin(k as f32 / n as f32 * TAU) * radius,
                )
        })
        .collect();
    kit.mesh.tube(&path, &vec![bar; path.len()], 6, false, None);
}

fn bar_stool(kit: &mut Kit, color: &str) {
    let steel = "#17181a|steel";
    // Four splayed legs from under the seat to the floor, a foot ring a third of the way up.
    for k in 0..4 {
        let a = PI * 0.25 + k as f32 * PI * 0.5;
        let dir = Vec3::new(cos(a), 0.0, sin(a));
        kit.pole(dir * 0.13 + Vec3::Y * 0.7, dir * 0.24, 0.011, steel);
    }
    hoop(kit, Vec3::Y * 0.27, 0.205, 0.008, steel);
    hoop(kit, Vec3::Y * 0.68, 0.14, 0.008, steel);
    // A round padded seat.
    lathe(
        kit,
        Vec3::ZERO,
        &[
            (0.17, 0.7),
            (0.19, 0.715),
            (0.195, 0.75),
            (0.18, 0.775),
            (0.12, 0.787),
            (0.0, 0.79),
        ],
        20,
        &format!("{color}|leather"),
    );
    // A curved back rest on a timber post behind the sitter.
    boxed(
        kit,
        Vec3::new(0.0, 0.86, -0.175),
        Vec3::new(0.05, 0.3, 0.022),
        "#9a6a3a|wood",
    );
    kit.ink("#2a211d|leather", TilePlane::Xy);
    let n = 8;
    for k in 0..n {
        let (a0, a1) = (
            (k as f32 / n as f32 - 0.5) * 1.5,
            ((k + 1) as f32 / n as f32 - 0.5) * 1.5,
        );
        let p = |a: f32, r: f32, y: f32| Vec3::new(sin(a) * r, y, 0.02 - cos(a) * r);
        let (r0, r1, y0, y1) = (0.2, 0.235, 0.9, 1.07);
        kit.mesh
            .quad_p(p(a1, r0, y0), p(a0, r0, y0), p(a0, r0, y1), p(a1, r0, y1));
        kit.mesh
            .quad_p(p(a0, r1, y0), p(a1, r1, y0), p(a1, r1, y1), p(a0, r1, y1));
        kit.mesh
            .quad_p(p(a0, r0, y1), p(a0, r1, y1), p(a1, r1, y1), p(a1, r0, y1));
        kit.mesh
            .quad_p(p(a0, r1, y0), p(a0, r0, y0), p(a1, r0, y0), p(a1, r1, y0));
    }
    for a in [-0.75f32, 0.75] {
        let p = |r: f32, y: f32| Vec3::new(sin(a) * r, y, 0.02 - cos(a) * r);
        let q = [p(0.2, 0.9), p(0.235, 0.9), p(0.235, 1.07), p(0.2, 1.07)];
        if a > 0.0 {
            kit.mesh.quad_p(q[0], q[1], q[2], q[3]);
        } else {
            kit.mesh.quad_p(q[1], q[0], q[3], q[2]);
        }
    }
}

fn table_top(kit: &mut Kit, w: f32, d: f32, y: f32, color: &str) {
    kit.ink(&format!("{color}|wood"), TilePlane::Xz);
    kit.mesh
        .cuboid(Vec3::new(-w * 0.5, y - 0.04, -d * 0.5), Vec3::new(w * 0.5, y, d * 0.5));
}

fn bar_table(kit: &mut Kit, color: &str) {
    table_top(kit, 0.75, 0.75, 1.05, color);
    lathe(
        kit,
        Vec3::ZERO,
        &[
            (0.24, 0.0),
            (0.24, 0.012),
            (0.05, 0.035),
            (0.032, 0.06),
            (0.032, 0.99),
            (0.11, 1.01),
        ],
        16,
        "#8a6a2c|brass",
    );
}

fn long_table(kit: &mut Kit, color: &str) {
    table_top(kit, 2.4, 0.8, 1.05, color);
    // Crossed timber legs at each end and a rail between them.
    let wood = format!("{color}|wood");
    kit.ink(&wood, TilePlane::Xy);
    for x in [-0.95f32, 0.95] {
        kit.mesh
            .beam(Vec3::new(x, 0.0, -0.33), Vec3::new(x, 1.01, 0.33), 0.07, 0.05, Vec3::X);
        kit.mesh.beam(
            Vec3::new(x + 0.051, 0.0, 0.33),
            Vec3::new(x + 0.051, 1.01, -0.33),
            0.07,
            0.05,
            Vec3::X,
        );
    }
    kit.mesh.beam(
        Vec3::new(-0.95, 0.5, 0.0),
        Vec3::new(0.95, 0.5, 0.0),
        0.05,
        0.07,
        Vec3::Y,
    );
}

/// A straight run of bar: a panelled front, a thick top with an overhang, a brass foot rail.
fn bar_counter(kit: &mut Kit, length: f32, color: &str) {
    let run = Run::new(Vec2::new(-length * 0.5, 0.0), Vec2::new(length * 0.5, 0.0));
    let wood = format!("{color}|wood");
    // The customer's side is +Z, which the run faces.
    kit.piece(&run, length * 0.5, 0.0, length, 1.02, -0.5, 0.0, &wood);
    kit.piece(&run, length * 0.5, 0.0, length + 0.02, 0.12, 0.0, 0.006, "#17181a");
    let panels = (length / 0.62).round().max(1.0) as usize;
    for k in 0..panels {
        let x = (k as f32 + 0.5) * length / panels as f32;
        let w = length / panels as f32 - 0.12;
        for (y, h) in [(0.2, 0.04), (0.9, 0.04)] {
            kit.piece(&run, x, y, w, h, 0.0, 0.016, &wood);
        }
        for dx in [-w * 0.5 + 0.02, w * 0.5 - 0.02] {
            kit.piece(&run, x + dx, 0.2, 0.04, 0.74, 0.0, 0.016, &wood);
        }
    }
    kit.ink("#2b1a12|wood", TilePlane::Xz);
    kit.mesh.cuboid(
        Vec3::new(-length * 0.5 - 0.03, 1.02, -0.56),
        Vec3::new(length * 0.5 + 0.03, 1.075, 0.22),
    );
    kit.pole(
        Vec3::new(-length * 0.5, 0.2, 0.2),
        Vec3::new(length * 0.5, 0.2, 0.2),
        0.02,
        "#b08a3a|brass",
    );
    let posts = (length / 1.3).ceil() as usize;
    for k in 0..=posts {
        let x = -length * 0.5 + 0.05 + (length - 0.1) * k as f32 / posts as f32;
        kit.pole(Vec3::new(x, 0.2, 0.2), Vec3::new(x, 0.2, 0.0), 0.012, "#b08a3a|brass");
    }
}

/// A padded bench with a high buttoned back, `length` long, its back to -Z.
fn booth(kit: &mut Kit, length: f32, color: &str) {
    let fabric = format!("{color}|velvet");
    boxed(
        kit,
        Vec3::new(0.0, 0.2, 0.0),
        Vec3::new(length, 0.4, 0.56),
        "#22170f|wood",
    );
    // One long seat cushion with a rolled front, and a fluted back.
    boxed(
        kit,
        Vec3::new(0.0, 0.45, 0.02),
        Vec3::new(length - 0.02, 0.1, 0.5),
        &fabric,
    );
    kit.ink(&fabric, TilePlane::Xy);
    kit.mesh.cylinder(
        Vec3::new(-length * 0.5 + 0.01, 0.45, 0.27),
        Vec3::new(length * 0.5 - 0.01, 0.45, 0.27),
        0.05,
        0.05,
        10,
        true,
    );
    let flutes = (length / 0.16).round().max(1.0) as usize;
    for k in 0..flutes {
        let x = -length * 0.5 + (k as f32 + 0.5) * length / flutes as f32;
        let w = length / flutes as f32 * 0.5 - 0.004;
        kit.mesh
            .cylinder(Vec3::new(x, 0.52, -0.25), Vec3::new(x, 1.16, -0.265), w, w, 8, true);
    }
    boxed(
        kit,
        Vec3::new(0.0, 0.62, -0.3),
        Vec3::new(length, 1.24, 0.05),
        "#22170f|wood",
    );
    boxed(
        kit,
        Vec3::new(0.0, 1.25, -0.29),
        Vec3::new(length + 0.04, 0.04, 0.1),
        "#22170f|wood",
    );
}

fn armchair(kit: &mut Kit, color: &str) {
    let fabric = format!("{color}|velvet");
    kit.ink(&fabric, TilePlane::Xy);
    kit.mesh
        .ellipsoid(Vec3::new(0.0, 0.36, 0.02), Vec3::new(0.3, 0.1, 0.3), 14, 6);
    boxed(kit, Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.66, 0.22, 0.62), &fabric);
    kit.ink(&fabric, TilePlane::Xy);
    // A tub back that wraps round into the arms.
    let n = 12;
    for k in 0..n {
        let (a0, a1) = (
            -0.25 + k as f32 / n as f32 * (PI + 0.5),
            -0.25 + (k + 1) as f32 / n as f32 * (PI + 0.5),
        );
        let top = |a: f32| 0.56 + 0.2 * pow(sin(a - 0.0).max(0.0), 1.5);
        let p = |a: f32, r: f32, y: f32| Vec3::new(cos(a) * r, y, -sin(a) * r * 0.92 + 0.02);
        let (r0, r1) = (0.3, 0.39);
        kit.mesh
            .quad_p(p(a0, r1, 0.1), p(a1, r1, 0.1), p(a1, r1, top(a1)), p(a0, r1, top(a0)));
        kit.mesh
            .quad_p(p(a1, r0, 0.3), p(a0, r0, 0.3), p(a0, r0, top(a0)), p(a1, r0, top(a1)));
        kit.mesh.quad_p(
            p(a0, r0, top(a0)),
            p(a0, r1, top(a0)),
            p(a1, r1, top(a1)),
            p(a1, r0, top(a1)),
        );
    }
    for (x, z) in [(-0.27, 0.25), (0.27, 0.25), (-0.27, -0.25), (0.27, -0.25)] {
        kit.pole(Vec3::new(x, 0.0, z), Vec3::new(x, 0.1, z), 0.02, "#9a6a3a|wood");
    }
}

/// A cone shade on a cord. The origin is where the cord meets the ceiling: the lamp hangs below y = 0.
fn pendant_lamp(kit: &mut Kit, drop: f32, color: &str) {
    kit.pole(Vec3::ZERO, Vec3::Y * -(drop - 0.2), 0.004, "#101010");
    lathe(
        kit,
        Vec3::Y * -drop,
        &[
            (0.0, 0.26),
            (0.03, 0.26),
            (0.035, 0.2),
            (0.06, 0.17),
            (0.2, 0.06),
            (0.205, 0.045),
        ],
        20,
        &format!("{color}|steel"),
    );
    // The inside of the shade, pale so it carries the light down.
    kit.ink("#e9dfc8", TilePlane::Xy);
    kit.mesh.cylinder(
        Vec3::Y * (-drop + 0.05),
        Vec3::Y * (-drop + 0.165),
        0.196,
        0.058,
        20,
        false,
    );
    kit.ink("#ffd9a0|glow", TilePlane::Xy);
    kit.mesh
        .ellipsoid(Vec3::Y * (-drop + 0.1), Vec3::new(0.032, 0.045, 0.032), 10, 6);
}

fn bottle(kit: &mut Kit, color: &str, seed: u32) {
    let tall = 0.26 + 0.07 * hash::rand01(seed, 1);
    let r = 0.034 + 0.01 * hash::rand01(seed, 2);
    let shoulder = tall * (0.52 + 0.12 * hash::rand01(seed, 3));
    lathe(
        kit,
        Vec3::ZERO,
        &[
            (r * 0.9, 0.0),
            (r, 0.008),
            (r, shoulder),
            (r * 0.8, shoulder + 0.03),
            (0.014, shoulder + 0.07),
            (0.013, tall - 0.012),
            (0.016, tall - 0.01),
            (0.016, tall),
        ],
        14,
        &format!("{color}|glaze"),
    );
    // A label round the body.
    let label = ["#e9dfc8", "#1b1b1b", "#b8322a", "#e3c66a", "#2c4a7a"][(hash::rand01(seed, 4) * 5.0) as usize % 5];
    kit.ink(label, TilePlane::Xy);
    kit.mesh.cylinder(
        Vec3::Y * shoulder * 0.3,
        Vec3::Y * shoulder * 0.8,
        r + 0.0008,
        r + 0.0008,
        14,
        false,
    );
    kit.ink("#c9a23a|brass", TilePlane::Xy);
    kit.mesh.cylinder(
        Vec3::Y * (tall - 0.03),
        Vec3::Y * (tall + 0.002),
        0.0145,
        0.0145,
        10,
        true,
    );
}

fn pint_glass(kit: &mut Kit, color: &str) {
    // The beer, and the glass round it as a thin shell open at the top.
    lathe(
        kit,
        Vec3::ZERO,
        &[(0.027, 0.006), (0.036, 0.12), (0.036, 0.121)],
        16,
        &format!("{color}|glaze"),
    );
    lathe(
        kit,
        Vec3::ZERO,
        &[(0.0355, 0.121), (0.037, 0.138), (0.0, 0.14)],
        16,
        "#f3ead2",
    );
    kit.ink("#ffffff|glass", TilePlane::Xy);
    kit.mesh.cylinder(Vec3::ZERO, Vec3::Y * 0.15, 0.03, 0.041, 16, false);
    kit.mesh
        .cylinder(Vec3::Y * 0.15, Vec3::Y * 0.005, 0.039, 0.028, 16, false);
}

fn candle(kit: &mut Kit) {
    kit.ink("#ffffff|glass", TilePlane::Xy);
    kit.mesh.cylinder(Vec3::ZERO, Vec3::Y * 0.075, 0.034, 0.036, 14, false);
    lathe(
        kit,
        Vec3::ZERO,
        &[(0.03, 0.0), (0.03, 0.045), (0.0, 0.047)],
        14,
        "#efe6cf",
    );
    kit.ink("#ffb45a|glow", TilePlane::Xy);
    kit.mesh
        .ellipsoid(Vec3::Y * 0.062, Vec3::new(0.006, 0.014, 0.006), 6, 4);
}

fn beer_taps(kit: &mut Kit, taps: usize) {
    let brass = "#b08a3a|brass";
    let w = 0.11 * taps as f32;
    kit.pole(
        Vec3::new(-w * 0.5, 0.0, 0.0),
        Vec3::new(-w * 0.5, 0.32, 0.0),
        0.02,
        brass,
    );
    kit.pole(Vec3::new(w * 0.5, 0.0, 0.0), Vec3::new(w * 0.5, 0.32, 0.0), 0.02, brass);
    kit.pole(
        Vec3::new(-w * 0.5 - 0.02, 0.32, 0.0),
        Vec3::new(w * 0.5 + 0.02, 0.32, 0.0),
        0.028,
        brass,
    );
    for k in 0..taps {
        let x = -w * 0.5 + (k as f32 + 0.5) * w / taps as f32;
        kit.pole(Vec3::new(x, 0.32, 0.0), Vec3::new(x, 0.3, 0.07), 0.009, "#c8ccd0|steel");
        kit.pole(
            Vec3::new(x, 0.3, 0.07),
            Vec3::new(x, 0.24, 0.075),
            0.008,
            "#c8ccd0|steel",
        );
        let badge = ["#1b1b1b", "#b8322a", "#e3c66a", "#2c4a7a", "#2f5a3a", "#e9dfc8"][k % 6];
        kit.ink(badge, TilePlane::Xy);
        kit.mesh
            .cylinder(Vec3::new(x, 0.35, 0.0), Vec3::new(x, 0.47, 0.012), 0.012, 0.02, 8, true);
    }
    boxed(
        kit,
        Vec3::new(0.0, 0.006, 0.08),
        Vec3::new(w + 0.1, 0.012, 0.14),
        "#c8ccd0|steel",
    );
}

/// A timber power pole: crossarm along X with insulators, a lower arm, an optional street lantern reaching out over +X.
fn power_pole(kit: &mut Kit, height: f32, lamp: bool, transformer: bool) {
    let wood = "#4a3e33|wood";
    kit.ink(wood, TilePlane::Xy);
    kit.mesh
        .cylinder(Vec3::ZERO, Vec3::Y * (height + 0.9), 0.16, 0.11, 12, true);
    kit.mesh.beam(
        Vec3::new(-1.0, height, 0.13),
        Vec3::new(1.0, height, 0.13),
        0.1,
        0.1,
        Vec3::Y,
    );
    kit.mesh.beam(
        Vec3::new(-0.6, height - 1.5, 0.13),
        Vec3::new(0.6, height - 1.5, 0.13),
        0.09,
        0.09,
        Vec3::Y,
    );
    for (a, b) in [
        (
            Vec3::new(-0.55, height - 0.02, 0.13),
            Vec3::new(0.0, height - 0.6, 0.13),
        ),
        (Vec3::new(0.55, height - 0.02, 0.13), Vec3::new(0.0, height - 0.6, 0.13)),
    ] {
        kit.pole(a, b, 0.012, "#6a6d6e|steel");
    }
    for k in 0..4 {
        let x = (k as f32 / 3.0 - 0.5) * 1.9;
        lathe(
            kit,
            Vec3::new(x, height + 0.05, 0.13),
            &[(0.02, 0.0), (0.035, 0.02), (0.02, 0.035), (0.035, 0.05), (0.015, 0.07)],
            8,
            "#6b3a2a|glaze",
        );
    }
    if transformer {
        lathe(
            kit,
            Vec3::new(0.0, height - 2.5, -0.42),
            &[(0.26, 0.0), (0.27, 0.02), (0.27, 0.72), (0.2, 0.78)],
            14,
            "#7c8286|steel",
        );
        boxed(
            kit,
            Vec3::new(0.0, height - 2.3, -0.2),
            Vec3::new(0.3, 0.08, 0.3),
            "#3b3b3b|steel",
        );
    }
    if lamp {
        let y = height - 0.7;
        let path: Vec<Vec3> = (0..=8)
            .map(|k| {
                Vec3::new(
                    0.12 + 2.3 * (k as f32 / 8.0),
                    y + 0.5 * sin(k as f32 / 8.0 * PI * 0.5),
                    0.0,
                )
            })
            .collect();
        kit.ink("#8a8f92|steel", TilePlane::Xy);
        kit.mesh.tube(&path, &vec![0.03; path.len()], 8, true, None);
        boxed(
            kit,
            Vec3::new(2.6, y + 0.5, 0.0),
            Vec3::new(0.62, 0.09, 0.26),
            "#8a8f92|steel",
        );
        boxed(
            kit,
            Vec3::new(2.62, y + 0.45, 0.0),
            Vec3::new(0.46, 0.02, 0.2),
            "#fff1d8|glow",
        );
    }
}

/// A shop awning to hang on a wall at the origin, reaching out to +Z: an iron deck, a fascia with a word on it, rods back to the wall.
fn awning(kit: &mut Kit, width: f32, reach: f32, color: &str, word: &str) {
    let run = Run::new(Vec2::new(-width * 0.5, 0.0), Vec2::new(width * 0.5, 0.0));
    let (lo, hi) = (3.05, 3.45);
    kit.piece(&run, width * 0.5, lo + 0.1, width, 0.12, 0.0, reach, "#4a4d4e|iron");
    kit.piece(&run, width * 0.5, lo, width, hi - lo, reach - 0.06, reach, color);
    for x in [0.03, width - 0.03] {
        kit.piece(&run, x, lo, 0.06, hi - lo, 0.0, reach, color);
    }
    for x in [0.6, width - 0.6] {
        kit.pole(
            run.p(x, 0.02, lo + 2.0),
            run.p(x, reach - 0.2, hi),
            0.012,
            "#b9bdb4|steel",
        );
    }
    if !word.is_empty() {
        kit.letters(
            &run.shifted(reach),
            word,
            width * 0.5,
            lo + 0.1,
            0.2,
            width * 0.8,
            0.008,
            0.8,
            "#f4f3ee|glaze",
        );
    }
    for k in 0..(width / 2.5).ceil() as usize {
        let at = run.at((k as f32 + 0.5) * width / (width / 2.5).ceil(), reach * 0.5);
        kit.ink("#fff0d0|glow", TilePlane::Xz);
        kit.mesh
            .cylinder(v3(at, lo + 0.07), v3(at, lo + 0.1), 0.09, 0.09, 10, true);
    }
}

/// How a car's body runs from tail to nose.
struct Shape {
    length: f32,
    half: f32,
    /// The top of the body along its length: (z from the tail as a fraction, height).
    top: &'static [(f32, f32)],
    /// The shoulder under the glass.
    belt: &'static [(f32, f32)],
    /// Where the pillars between the side windows stand, as fractions of the length.
    pillars: &'static [f32],
    axles: (f32, f32),
    wheel: f32,
}

pub const CAR_STYLES: [&str; 5] = ["hatch", "sedan", "wagon", "ute", "van"];

fn shape(style: &str) -> Shape {
    match style {
        "sedan" => Shape {
            length: 4.7,
            half: 0.9,
            top: &[
                (0.0, 0.78),
                (0.03, 0.98),
                (0.17, 1.02),
                (0.3, 1.38),
                (0.42, 1.44),
                (0.58, 1.43),
                (0.74, 0.99),
                (0.93, 0.86),
                (1.0, 0.76),
            ],
            belt: &[(0.0, 0.76), (0.05, 0.94), (0.72, 0.93), (0.93, 0.84), (1.0, 0.72)],
            pillars: &[0.47],
            axles: (0.2, 0.8),
            wheel: 0.32,
        },
        "wagon" => Shape {
            length: 4.75,
            half: 0.9,
            top: &[
                (0.0, 0.8),
                (0.02, 1.2),
                (0.06, 1.42),
                (0.3, 1.47),
                (0.58, 1.45),
                (0.74, 0.99),
                (0.93, 0.86),
                (1.0, 0.76),
            ],
            belt: &[(0.0, 0.78), (0.05, 0.96), (0.72, 0.93), (0.93, 0.84), (1.0, 0.72)],
            pillars: &[0.24, 0.47],
            axles: (0.2, 0.8),
            wheel: 0.32,
        },
        "ute" => Shape {
            length: 5.1,
            half: 0.92,
            top: &[
                (0.0, 0.85),
                (0.02, 1.06),
                (0.385, 1.06),
                (0.4, 1.6),
                (0.47, 1.68),
                (0.6, 1.66),
                (0.72, 1.14),
                (0.93, 1.02),
                (1.0, 0.9),
            ],
            belt: &[
                (0.0, 0.83),
                (0.02, 1.0),
                (0.38, 1.0),
                (0.42, 1.1),
                (0.7, 1.08),
                (0.93, 1.0),
                (1.0, 0.86),
            ],
            pillars: &[0.52],
            axles: (0.2, 0.79),
            wheel: 0.37,
        },
        "van" => Shape {
            length: 4.9,
            half: 0.95,
            top: &[
                (0.0, 0.9),
                (0.015, 1.8),
                (0.05, 1.92),
                (0.7, 1.9),
                (0.8, 1.72),
                (0.9, 1.1),
                (0.97, 0.98),
                (1.0, 0.86),
            ],
            belt: &[(0.0, 0.88), (0.03, 1.08), (0.86, 1.06), (0.97, 0.96), (1.0, 0.82)],
            pillars: &[0.3, 0.62],
            axles: (0.2, 0.82),
            wheel: 0.33,
        },
        _ => Shape {
            length: 4.15,
            half: 0.87,
            top: &[
                (0.0, 0.82),
                (0.02, 1.1),
                (0.1, 1.4),
                (0.28, 1.47),
                (0.52, 1.46),
                (0.7, 1.0),
                (0.92, 0.86),
                (1.0, 0.76),
            ],
            belt: &[(0.0, 0.8), (0.04, 0.97), (0.68, 0.94), (0.92, 0.84), (1.0, 0.72)],
            pillars: &[0.2, 0.44],
            axles: (0.19, 0.8),
            wheel: 0.31,
        },
    }
}

/// A smooth curve through (t, value) pairs: a Catmull-Rom spline whose tangents are limited so that it never
/// overshoots a flat run, as a bonnet or a roof is.
fn along(curve: &[(f32, f32)], t: f32) -> f32 {
    let n = curve.len();
    let slope = |i: usize| -> f32 {
        if i == 0 || i + 1 >= n {
            return 0.0;
        }
        let (a, b) = (
            (curve[i].1 - curve[i - 1].1) / (curve[i].0 - curve[i - 1].0).max(1e-6),
            (curve[i + 1].1 - curve[i].1) / (curve[i + 1].0 - curve[i].0).max(1e-6),
        );
        if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
    };
    for i in 1..n {
        if t <= curve[i].0 {
            let h = (curve[i].0 - curve[i - 1].0).max(1e-6);
            let u = ((t - curve[i - 1].0) / h).clamp(0.0, 1.0);
            let (u2, u3) = (u * u, u * u * u);
            return (2.0 * u3 - 3.0 * u2 + 1.0) * curve[i - 1].1
                + (u3 - 2.0 * u2 + u) * h * slope(i - 1)
                + (-2.0 * u3 + 3.0 * u2) * curve[i].1
                + (u3 - u2) * h * slope(i);
        }
    }
    curve.last().map_or(0.0, |c| c.1)
}

/// How many points a car's cross-section has between the wheel arch and the middle of the roof once it is rounded.
const ROUND: usize = 3;
/// Points in a rounded cross-section: the three under the floor, then `ROUND` to each of the eight spans above.
const RING: usize = 3 + 8 * ROUND + 1;

/// Rounds a twelve-point cross-section: the floor and the arch keep their corners, and the body from the arch to the
/// roof becomes a smooth curve through the other points.
fn rounded(ring: &[Vec2; 12]) -> [Vec2; RING] {
    let mut out = [Vec2::ZERO; RING];
    out[..3].copy_from_slice(&ring[..3]);
    for span in 0..8 {
        let i = 3 + span;
        let (p0, p1, p2, p3) = (ring[(i - 1).max(3)], ring[i], ring[i + 1], ring[(i + 2).min(11)]);
        // Tangents no longer than the shorter span beside them: points that crowd together, as over a wheel arch,
        // would otherwise throw the curve into a loop.
        let reach = p1.distance(p2);
        let tangent = |before: Vec2, at: Vec2, after: Vec2| {
            let m = (after - before) * 0.5;
            let limit = [before.distance(at), at.distance(after)]
                .into_iter()
                .filter(|d| *d > 1e-5)
                .fold(reach, f32::min);
            m.clamp_length_max(limit)
        };
        let (m1, m2) = (tangent(p0, p1, p2), tangent(p1, p2, p3));
        for k in 0..ROUND {
            let u = k as f32 / ROUND as f32;
            let (u2, u3) = (u * u, u * u * u);
            out[3 + span * ROUND + k] = p1 * (2.0 * u3 - 3.0 * u2 + 1.0)
                + m1 * (u3 - 2.0 * u2 + u)
                + p2 * (-2.0 * u3 + 3.0 * u2)
                + m2 * (u3 - u2);
        }
    }
    out[RING - 1] = ring[11];
    out
}

/// A car: lofted body panels with wheel arches cut into them, a glasshouse with pillars, lamps, bumpers, mirrors and wheels.
#[allow(clippy::too_many_lines)]
pub fn car(kit: &mut Kit, style: &str, color: &str, clear_glass: bool, lights: f32) {
    let s = shape(style);
    let paint = format!("{color}|glaze");
    let glass = if clear_glass { "#c8d4d8|glass" } else { "#090c0f|glaze" };
    let dark = "#0b0b0c";
    let trim = "#141516";
    let (len, sill) = (s.length - 0.36, 0.2);
    let z_of = |t: f32| (t - 0.5) * len;
    let stations = (len / 0.045).ceil() as usize;
    let arch_r = s.wheel + 0.065;
    // The half-width narrows to the nose and the tail, and the valance tucks up.
    let ends = |t: f32| ((t - 0.5).abs() * 2.0 - (1.0 - 0.9 / len)).max(0.0) / (0.9 / len);
    let width = |t: f32| s.half * (1.0 - 0.14 * pow(ends(t), 3.0) - 0.02 * ends(t) - 0.05 * (t - 0.45) * (t - 0.45));
    let section = |t: f32| -> ([Vec2; 12], bool) {
        let z = z_of(t);
        let w = width(t);
        let top = along(s.top, t);
        let belt = along(s.belt, t).min(top - 0.07);
        let glazed = top - belt > 0.2;
        let low = sill + 0.05 * pow(ends(t), 2.0);
        let arch = [s.axles.0, s.axles.1]
            .iter()
            .map(|a| {
                let dz = z - z_of(*a);
                if dz.abs() < arch_r {
                    s.wheel + (arch_r * arch_r - dz * dz).sqrt()
                } else {
                    0.0
                }
            })
            .fold(low + 0.002, f32::max);
        // How far it is a glasshouse here, eased so that the section never jumps between two stations.
        let house = smoothstep(0.1, 0.32, top - belt);
        let lean = 0.25 + 0.11 * house;
        let wr = w - lean * (top - belt) - 0.015;
        // From the middle of the floor, out and round the side, to the middle of the roof.
        (
            [
                Vec2::new(0.0, low),
                Vec2::new(w - 0.3, low),
                Vec2::new(w - 0.3, arch),
                // The side keeps its own lines over a wheel; the arch only cuts them off from below.
                Vec2::new(w - 0.02, arch),
                Vec2::new(w + 0.012, (low + 0.07).max(arch + 0.004)),
                Vec2::new(w + 0.03, (low + (belt - low) * 0.55).max(arch + 0.03)),
                Vec2::new(w + 0.012, belt - 0.05),
                Vec2::new(w - 0.012, belt),
                Vec2::new(wr + 0.012, top - 0.06),
                Vec2::new(wr - 0.04, top - 0.012),
                Vec2::new(wr * 0.6, top + 0.012 * house),
                Vec2::new(0.0, top + 0.02 * house),
            ],
            glazed,
        )
    };
    // Past each end the section closes in on the bumper, a quarter of a round, so nose and tail are not cut off flat.
    const CAP: usize = 5;
    let cap_depth = 0.18;
    let total = stations + 2 * CAP;
    let station = |k: usize| -> ([Vec2; RING], bool, f32, f32) {
        let inner = k.clamp(CAP, CAP + stations) - CAP;
        let t = inner as f32 / stations as f32;
        let (ring, glazed) = section(t);
        let mut ring = rounded(&ring);
        let past = if k < CAP {
            CAP - k
        } else {
            k.saturating_sub(CAP + stations)
        };
        let mut z = z_of(t);
        if past > 0 {
            let u = past as f32 / CAP as f32;
            let (shrink, push) = ((1.0 - u * u).max(0.0).sqrt(), sin(u * std::f32::consts::FRAC_PI_2));
            let mid = along(s.belt, t) * 0.62 + 0.12;
            for p in ring.iter_mut() {
                p.x *= 0.72 + 0.28 * shrink;
                p.y = mid + (p.y - mid) * (0.3 + 0.7 * shrink);
            }
            z += if k < CAP { -cap_depth * push } else { cap_depth * push };
        }
        (ring, glazed, t, z)
    };
    let mut prev: Option<([Vec2; RING], bool, f32, f32)> = None;
    for k in 0..=total {
        let (ring, glazed, t, z1) = station(k);
        if let Some((before, was, t0, z0)) = prev {
            let mid = (t0 + t) * 0.5;
            let slope = (along(s.top, t) - along(s.top, t0)).abs() / (z_of(t) - z_of(t0)).max(1e-4);
            let both = glazed && was && k > CAP && k <= CAP + stations;
            let pillar = s.pillars.iter().any(|p| (mid - p).abs() < 0.045 / len);
            // The first and last of the side glass are pillars as well.
            let edge = !(section(mid + 0.07 / len).1 && section(mid - 0.07 / len).1);
            for side in [-1.0f32, 1.0] {
                for j in 0..RING - 1 {
                    // Which span of the twelve-point section this strip belongs to.
                    let span = if j < 3 { j } else { 3 + (j - 3) / ROUND };
                    let spec = match span {
                        0..=2 => dark,
                        7 if both && !pillar && !edge && slope < 0.75 => glass,
                        8..=10 if both && slope > 0.42 && !edge => glass,
                        7..=10 if both && slope > 0.42 && edge => trim,
                        _ => paint.as_str(),
                    };
                    kit.ink(spec, TilePlane::Xy);
                    let p = |r: &[Vec2; RING], i: usize, z: f32| Vec3::new(r[i].x * side, r[i].y, z);
                    let q = [
                        p(&before, j, z0),
                        p(&ring, j, z1),
                        p(&ring, j + 1, z1),
                        p(&before, j + 1, z0),
                    ];
                    // Triangles, not quads: where the section changes quickly a quad twists, and a twisted
                    // quad has no one normal to shade by.
                    if side > 0.0 {
                        kit.mesh.tri_p(q[0], q[1], q[2]);
                        kit.mesh.tri_p(q[0], q[2], q[3]);
                    } else {
                        kit.mesh.tri_p(q[1], q[0], q[3]);
                        kit.mesh.tri_p(q[1], q[3], q[2]);
                    }
                }
            }
        }
        // The tail and the nose are closed.
        if k == 0 || k == total {
            kit.ink(&paint, TilePlane::Xy);
            let mut outline: Vec<Vec3> = ring[3..].iter().map(|p| Vec3::new(p.x, p.y, z1)).collect();
            outline.extend(ring[3..].iter().rev().map(|p| Vec3::new(-p.x, p.y, z1)));
            if k == 0 {
                outline.reverse();
            }
            kit.mesh.poly_p(&outline);
        }
        prev = Some((ring, glazed, t, z1));
    }
    let at = |t: f32, x: f32, y: f32| Vec3::new(x * width(t), y, z_of(t));
    // Wheels: tyres with rounded shoulders, alloy rims with spokes.
    for (a, front) in [(s.axles.0, false), (s.axles.1, true)] {
        for side in [-1.0f32, 1.0] {
            let w = width(a);
            let (x0, x1) = (side * (w - 0.215), side * (w - 0.005));
            let c = |x: f32| Vec3::new(x, s.wheel, z_of(a));
            kit.ink("#0d0d0e|leather", TilePlane::Xy);
            let r = s.wheel;
            kit.mesh.cylinder(c(x0), c(x0 + side * 0.03), r - 0.03, r, 20, true);
            kit.mesh
                .cylinder(c(x0 + side * 0.03), c(x1 - side * 0.03), r, r, 20, false);
            kit.mesh.cylinder(c(x1 - side * 0.03), c(x1), r, r - 0.035, 20, false);
            kit.mesh
                .cylinder(c(x1), c(x1 - side * 0.02), r - 0.035, r * 0.66, 20, false);
            kit.ink("#9da1a6|steel", TilePlane::Xy);
            kit.mesh
                .cylinder(c(x1 - side * 0.02), c(x1 - side * 0.05), r * 0.66, r * 0.6, 20, false);
            kit.ink("#1a1b1d", TilePlane::Xy);
            kit.mesh
                .cylinder(c(x1 - side * 0.05), c(x1 - side * 0.051), r * 0.6, 0.0, 20, false);
            kit.ink("#b4b8bd|steel", TilePlane::Xy);
            for spoke in 0..5 {
                let ang = spoke as f32 / 5.0 * TAU + if front { 0.3 } else { 0.9 };
                let dir = Vec3::new(0.0, cos(ang), sin(ang));
                kit.mesh.beam(
                    c(x1 - side * 0.03),
                    c(x1 - side * 0.022) + dir * r * 0.64,
                    0.05,
                    0.018,
                    Vec3::X,
                );
            }
            kit.mesh
                .cylinder(c(x1 - side * 0.045), c(x1 - side * 0.012), 0.06, 0.045, 10, true);
        }
    }
    // The nose: lamps swept back round the corners, a grille between, an intake and a plate under it.
    let nose = 1.0 - 0.02 / len;
    let belt_n = along(s.belt, 0.97);
    let top_n = along(s.top, 1.0 - 0.14 / len);
    let lamp_spec = if lights > 0.0 { "#fff6e0|glow" } else { "#dfe6ea|glaze" };
    for side in [-1.0f32, 1.0] {
        kit.ink(lamp_spec, TilePlane::Xy);
        // Headlamps lie on the round of the nose, swept back towards the wings.
        kit.mesh.ellipsoid(
            at(1.0, side * 0.66, top_n - 0.15) + Vec3::Z * 0.07,
            Vec3::new(0.25, 0.085, 0.15),
            14,
            8,
        );
        // A strip of running light under each.
        kit.ink(
            if lights > 0.0 { "#ffffff|glow" } else { "#e9edf0|glaze" },
            TilePlane::Xy,
        );
        kit.mesh.ellipsoid(
            at(1.0, side * 0.66, top_n - 0.245) + Vec3::Z * 0.105,
            Vec3::new(0.2, 0.016, 0.1),
            12,
            6,
        );
        kit.ink(
            if lights > 0.0 { "#fff6e0|glow" } else { "#ffb060|glaze" },
            TilePlane::Xy,
        );
        kit.mesh.ellipsoid(
            at(1.0, side * 0.66, sill + 0.26) + Vec3::Z * 0.09,
            Vec3::new(0.1, 0.035, 0.06),
            10,
            6,
        );
        // Tail lamps, red, wrapping the corners.
        kit.ink(
            if lights > 0.0 { "#ff2a1a|glow" } else { "#8a0f0a|glaze" },
            TilePlane::Xy,
        );
        let belt_t = along(s.belt, 0.03);
        kit.mesh.ellipsoid(
            at(0.0, side * 0.72, belt_t - 0.14) - Vec3::Z * 0.07,
            Vec3::new(0.16, 0.085, 0.11),
            12,
            8,
        );
        // Mirrors at the foot of the front pillars.
        let cowl = s
            .top
            .iter()
            .rev()
            .find(|p| p.1 > along(s.belt, p.0) + 0.3)
            .map_or(0.6, |p| p.0)
            + 0.06;
        let belt_c = along(s.belt, cowl);
        kit.ink(&paint, TilePlane::Xy);
        kit.mesh.ellipsoid(
            Vec3::new(side * (width(cowl) + 0.09), belt_c + 0.07, z_of(cowl)),
            Vec3::new(0.085, 0.055, 0.04),
            10,
            6,
        );
        // Door handles and the seams of the doors.
        for p in s.pillars.iter().chain(std::iter::once(&(cowl - 0.02))) {
            let x = side * (width(*p) + 0.022);
            kit.ink(trim, TilePlane::Xy);
            kit.mesh.cuboid(
                Vec3::new(x - 0.004, sill + 0.14, z_of(*p) - 0.004),
                Vec3::new(x + 0.004, along(s.belt, *p) - 0.03, z_of(*p) + 0.004),
            );
            kit.ink("#c8ccd0|steel", TilePlane::Xy);
            let hz = z_of(*p) + 0.16;
            if *p < cowl - 0.05 || s.pillars.len() == 1 {
                kit.mesh.cuboid(
                    Vec3::new(x - 0.012, along(s.belt, *p) - 0.13, hz - 0.07),
                    Vec3::new(x + 0.012, along(s.belt, *p) - 0.1, hz + 0.07),
                );
            }
        }
        // A dark sill under the doors.
        kit.ink(trim, TilePlane::Xy);
        let (za, zb) = (z_of(s.axles.0) + arch_r + 0.03, z_of(s.axles.1) - arch_r - 0.03);
        kit.mesh.cuboid(
            Vec3::new(side * s.half - 0.035, sill - 0.01, za),
            Vec3::new(side * s.half + 0.035, sill + 0.09, zb),
        );
    }
    let grille_y = top_n - 0.14;
    let out = Vec3::Z * (cap_depth - 0.035);
    boxed(
        kit,
        at(1.0, 0.0, grille_y) + out,
        Vec3::new(width(1.0) * 0.62, 0.1, 0.06),
        trim,
    );
    boxed(
        kit,
        at(1.0, 0.0, sill + 0.2) + out,
        Vec3::new(width(1.0) * 1.05, 0.13, 0.07),
        trim,
    );
    let _ = (belt_n, nose);
    boxed(
        kit,
        at(1.0, 0.0, sill + 0.36) + out + Vec3::Z * 0.03,
        Vec3::new(0.38, 0.11, 0.03),
        "#f1efe6",
    );
    boxed(
        kit,
        at(1.0, 0.0, grille_y) + out + Vec3::Z * 0.025,
        Vec3::new(0.12, 0.05, 0.03),
        "#c8ccd0|steel",
    );
    boxed(
        kit,
        at(0.0, 0.0, sill + 0.42) - out - Vec3::Z * 0.03,
        Vec3::new(0.38, 0.11, 0.03),
        "#f1efe6",
    );
    boxed(
        kit,
        at(0.0, 0.0, sill + 0.14) - out,
        Vec3::new(width(0.0) * 1.2, 0.1, 0.07),
        trim,
    );
    if clear_glass {
        // Seats and a dashboard, to be seen through the glass.
        let cabin: Vec<f32> = (0..=40).map(|k| k as f32 / 40.0).filter(|t| section(*t).1).collect();
        if let (Some(&t0), Some(&t1)) = (cabin.first(), cabin.last()) {
            let (z0, z1) = (z_of(t0) + 0.35, z_of(t1) - 0.75);
            let rows = if z1 - z0 > 1.3 { 2 } else { 1 };
            for row in 0..rows {
                let z = if rows == 1 {
                    z1 - 0.2
                } else {
                    z0 + (z1 - z0) * row as f32 + 0.1 - 0.35 * row as f32
                };
                for x in [-0.36f32, 0.36] {
                    boxed(kit, Vec3::new(x, 0.5, z), Vec3::new(0.48, 0.14, 0.48), "#1d1e21|cloth");
                    boxed(
                        kit,
                        Vec3::new(x, 0.82, z - 0.24),
                        Vec3::new(0.46, 0.62, 0.11),
                        "#1d1e21|cloth",
                    );
                    boxed(
                        kit,
                        Vec3::new(x, 1.19, z - 0.25),
                        Vec3::new(0.24, 0.16, 0.09),
                        "#1d1e21|cloth",
                    );
                }
            }
            boxed(
                kit,
                Vec3::new(0.0, along(s.belt, 0.7) - 0.16, z1 + 0.56),
                Vec3::new(s.half * 1.6, 0.16, 0.26),
                "#18191b",
            );
            let wheel_at = Vec3::new(0.36, along(s.belt, 0.7) + 0.02, z1 + 0.42);
            kit.ink(dark, TilePlane::Xy);
            let path: Vec<Vec3> = (0..=16)
                .map(|k| {
                    wheel_at
                        + Vec3::new(
                            cos(k as f32 / 16.0 * TAU) * 0.18,
                            sin(k as f32 / 16.0 * TAU) * 0.17,
                            sin(k as f32 / 16.0 * TAU) * 0.06,
                        )
                })
                .collect();
            kit.mesh.tube(&path, &vec![0.014; path.len()], 6, false, None);
            boxed(
                kit,
                Vec3::new(0.0, sill + 0.03, (z0 + z1) * 0.5),
                Vec3::new(s.half * 1.5, 0.04, z1 - z0 + 1.4),
                "#101112",
            );
        }
    }
}

pub fn register(registry: &mut Registry) {
    registry.add(
        NodeDef::new(
            "fitting",
            "build",
            "A piece of a bar or a street, made to size: a stool, tables, a bar counter, a booth, an armchair, a pendant lamp, a bottle, a pint, a candle, beer taps, a power pole, a shop awning. It stands on y = 0 and faces +Z; a pendant lamp hangs from y = 0.",
        )
        .param(ParamDef::choice("kind", &KINDS).doc("What to make."))
        .param(ParamDef::string("color", "").doc("Its main colour as `#rrggbb`: a stool's seat, a table's timber, a bottle's glass, a lamp's shade, an awning's fascia. Empty takes the usual one."))
        .param(ParamDef::float("length", 2.4).range(0.3, 30.0).doc("Length of a counter or a booth, width of an awning, height of a power pole's crossarm, drop of a pendant lamp: in metres."))
        .param(ParamDef::float("reach", 2.6).range(0.5, 6.0).doc("How far an awning reaches from its wall, in metres."))
        .param(ParamDef::string("word", "").doc("Lettering on an awning's fascia."))
        .param(ParamDef::int("count", 4).range(1.0, 12.0).doc("Taps on a beer font."))
        .param(ParamDef::bool("lamp", true).doc("A power pole carries a street lantern."))
        .param(ParamDef::bool("transformer", false).doc("A power pole carries a transformer."))
        .param(ParamDef::float("glow", 1.0).range(0.0, 50.0).doc("Strength of what glows: a lamp's bulb, a candle's flame, a pole's lantern. 0 switches it off."))
        .param(ParamDef::string("materials", "fitting").doc("Prefix of the material names this node makes."))
        .param(ParamDef::int("seed", 0).doc("Changes a bottle's shape and label."))
        .cook(|c| {
            let mut kit = Kit::new(c.str("materials"), c.f32("glow"));
            let kind = c.str("kind");
            let color = |usual: &str| if c.str("color").is_empty() { usual.to_owned() } else { c.str("color").to_owned() };
            let length = c.f32("length");
            match kind {
                "bar_stool" => bar_stool(&mut kit, &color("#4a5a45")),
                "bar_table" => bar_table(&mut kit, &color("#5a3622")),
                "long_table" => long_table(&mut kit, &color("#5a3622")),
                "bar_counter" => bar_counter(&mut kit, length, &color("#3a2216")),
                "booth" => booth(&mut kit, length, &color("#a8382c")),
                "armchair" => armchair(&mut kit, &color("#b8402e")),
                "pendant_lamp" => pendant_lamp(&mut kit, length.min(4.0), &color("#1a1b1c")),
                "bottle" => bottle(&mut kit, &color("#2f4a2a"), c.seed("seed")),
                "pint_glass" => pint_glass(&mut kit, &color("#c8861c")),
                "candle" => candle(&mut kit),
                "beer_taps" => beer_taps(&mut kit, c.usize("count")),
                "power_pole" => power_pole(&mut kit, length.max(4.0), c.bool("lamp"), c.bool("transformer")),
                _ => awning(&mut kit, length, c.f32("reach"), &color("#15181a"), c.str("word")),
            }
            if let Some(e) = kit.error.take() {
                return Err(e.into());
            }
            Ok(kit.mesh.into_geometry().into())
        }),
    );
    registry.add(
        NodeDef::new(
            "car",
            "build",
            "A car with real body panels: sides that tuck under and lean in, wheel arches cut into them over wheels with alloy rims, a glasshouse with pillars, a windscreen and rear screen, lamps, grille, bumpers, mirrors, plates, door seams and handles. The front faces +Z and the wheels stand on y = 0.",
        )
        .param(ParamDef::choice("style", &CAR_STYLES).doc("The body: a `hatch`, a `sedan`, a `wagon`, a `ute` with a tray, or a `van`."))
        .param(ParamDef::string("color", "#7a1d16").doc("Colour of the paint as `#rrggbb`."))
        .param(ParamDef::bool("clear_glass", false).doc("Glass you can see through, with seats and a dashboard behind it. Off gives dark glass, which is quicker to render in a street of parked cars."))
        .param(ParamDef::float("lights", 0.0).range(0.0, 50.0).doc("Strength of the head and tail lamps. 0 is off."))
        .param(ParamDef::string("materials", "car").doc("Prefix of the material names this node makes."))
        .cook(|c| {
            let mut kit = Kit::new(c.str("materials"), c.f32("lights"));
            car(&mut kit, c.str("style"), c.str("color"), c.bool("clear_glass"), c.f32("lights"));
            if let Some(e) = kit.error.take() {
                return Err(e.into());
            }
            Ok(kit.mesh.into_geometry().into())
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::cook_geometry;

    #[test]
    fn every_fitting_stands_on_the_floor_at_a_sensible_size() {
        for kind in KINDS {
            let geo = cook_geometry(&format!(
                r#"{{ "out": {{ "type": "fitting", "params": {{ "kind": "{kind}", "word": "BOOKS" }} }} }}"#
            ));
            let b = geo.bounds();
            assert!(geo.num_prims() > 10, "{kind}");
            if kind == "pendant_lamp" {
                assert!(b.max.y.abs() < 1e-3 && b.min.y < -1.0, "{kind}: {b:?}");
            } else if kind == "awning" {
                assert!(b.min.y > 2.9 && b.max.z > 2.5 && b.min.z > -0.01, "{kind}: {b:?}");
            } else {
                assert!(b.min.y.abs() < 0.02, "{kind}: {b:?}");
            }
        }
        let stool = cook_geometry(r#"{ "out": { "type": "fitting", "params": { "kind": "bar_stool" } } }"#).bounds();
        assert!((stool.max.y - 1.07).abs() < 0.02 && stool.size().x < 0.55);
    }

    #[test]
    fn a_car_is_round_in_section_and_closes_in_at_both_ends() {
        // The body's profile passes through its points without overshooting a flat run.
        let roof = [(0.0, 1.0), (0.3, 1.4), (0.6, 1.4), (1.0, 0.8)];
        for k in 0..=40 {
            let y = along(&roof, k as f32 / 40.0);
            assert!((0.8 - 1e-4..=1.4 + 1e-4).contains(&y), "{y}");
        }
        assert!((along(&roof, 0.3) - 1.4).abs() < 1e-5 && (along(&roof, 0.45) - 1.4).abs() < 1e-5);
        // Points crowded together, as over a wheel arch, do not throw the rounded section into a loop.
        let mut ring = [Vec2::ZERO; 12];
        for (i, p) in [
            (0.0, 0.2),
            (0.6, 0.2),
            (0.6, 0.68),
            (0.88, 0.68),
            (0.91, 0.684),
            (0.93, 0.71),
            (0.91, 0.89),
            (0.89, 0.94),
            (0.75, 1.4),
            (0.7, 1.44),
            (0.42, 1.47),
            (0.0, 1.48),
        ]
        .into_iter()
        .enumerate()
        {
            ring[i] = Vec2::new(p.0, p.1);
        }
        let round = rounded(&ring);
        for w in round[3..].windows(2) {
            assert!(w[1].y >= w[0].y - 1e-4, "the side never turns back down: {w:?}");
        }
        assert!(round.iter().all(|p| p.x <= 0.94));
        // Nose and tail narrow: the widest part of the body is not at either end.
        let geo = cook_geometry(r#"{ "out": { "type": "car", "params": { "style": "sedan" } } }"#);
        let b = geo.bounds();
        let at_nose = geo
            .positions()
            .iter()
            .filter(|p| p.z > b.max.z - 0.03 && p.y > 0.25)
            .map(|p| p.x.abs())
            .fold(0.0, f32::max);
        assert!(at_nose < b.max.x * 0.85, "{at_nose} of {}", b.max.x);
    }

    #[test]
    fn cars_have_wheels_in_their_arches_and_glass_above_the_belt() {
        for style in CAR_STYLES {
            let geo = cook_geometry(&format!(
                r#"{{ "out": {{ "type": "car", "params": {{ "style": "{style}" }} }} }}"#
            ));
            let b = geo.bounds();
            assert!(b.min.y.abs() < 0.01, "{style}: {b:?}");
            assert!(
                b.size().z > 4.0 && b.size().z < 5.3 && b.size().x > 1.7 && b.size().x < 2.3,
                "{style}: {b:?}"
            );
            assert!(b.max.y > 1.4 && b.max.y < 2.0, "{style}: {b:?}");
            assert!(geo.num_prims() > 1500, "{style}");
        }
        let clear = cook_geometry(r#"{ "out": { "type": "car", "params": { "clear_glass": true } } }"#);
        assert!(clear.materials.values().any(|m| m.transmission > 0.5));
    }
}
