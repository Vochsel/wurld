//! Bark as relief: a height and a colour at every point of a limb's
//! surface, by species. The mesher displaces the limb by the height where
//! its mesh is fine enough, so fissures and plates are real geometry that
//! catches light and casts shadow.

use super::species::{BarkKind, BarkSpec};
use wurld_core::hash::{hash_coords, unit_f32};
use wurld_core::math::smoothstep;
use wurld_core::noise::perlin3;
use wurld_core::{Vec2, Vec3};

/// Distances to the nearest and second nearest feature point, and a random
/// number for the nearest cell.
fn cells(p: Vec3, seed: u32) -> (f32, f32, f32) {
    let base = p.floor();
    let (ix, iy, iz) = (base.x as i32, base.y as i32, base.z as i32);
    let (mut f1, mut f2, mut id) = (f32::MAX, f32::MAX, 0u32);
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (cx, cy, cz) = (ix + dx, iy + dy, iz + dz);
                let h = hash_coords(seed, cx, cy, cz);
                let q = Vec3::new(
                    cx as f32 + unit_f32(h),
                    cy as f32 + unit_f32(h.rotate_left(11).wrapping_mul(0x9E37_79B9)),
                    cz as f32 + unit_f32(h.rotate_left(22).wrapping_mul(0x85EB_CA6B)),
                );
                let d = q.distance_squared(p);
                if d < f1 {
                    (f2, f1, id) = (f1, d, h);
                } else if d < f2 {
                    f2 = d;
                }
            }
        }
    }
    (f1.sqrt(), f2.sqrt(), unit_f32(id.wrapping_mul(0x27D4_EB2F)))
}

/// Relief and colour at a point on a limb.
///
/// `around` is the point's offset from the limb's centre line across the
/// limb (at the limb's own radius, so the pattern has no seam), `along` the
/// distance along the limb, both in metres. `radius` ages the bark: twigs
/// are smooth and take the twig colour. Returns the height in metres
/// (positive is outward) and the colour.
pub fn bark(spec: &BarkSpec, around: Vec2, along: f32, radius: f32, seed: u32) -> (f32, Vec3) {
    let mature = smoothstep(spec.mature * 0.12, spec.mature, radius);
    let s = spec.scale * (0.45 + 0.55 * mature);
    let at = |stretch: f32, scale: f32| Vec3::new(around.x / scale, along / (scale * stretch), around.y / scale);
    let grit = perlin3(Vec3::new(around.x, along * 0.5, around.y) / (s * 0.22), seed ^ 0x51);
    let blotch = perlin3(Vec3::new(around.x, along * 0.3, around.y) / (s * 5.0), seed ^ 0x77);
    let (height, mix, tone) = match spec.kind {
        BarkKind::Fissured => {
            let (f1, f2, id) = cells(at(6.5, s), seed);
            let (g1, g2, _) = cells(at(4.0, s * 0.42), seed ^ 0x9);
            let ridge = smoothstep(0.0, 0.42, f2 - f1);
            let fine = smoothstep(0.0, 0.5, g2 - g1);
            let h = ridge * (0.72 + 0.28 * fine) + 0.1 * grit - 0.75;
            (h, ridge * (0.55 + 0.45 * fine), 0.78 + 0.4 * id)
        }
        BarkKind::Plated => {
            let (f1, f2, id) = cells(at(2.6, s), seed);
            let plate = smoothstep(0.02, 0.2, f2 - f1);
            // Plates are built of thin flakes, each a small step.
            let flakes = ((perlin3(at(1.5, s * 0.5), seed ^ 0x33) * 0.5 + 0.5 + id) * 3.0).fract();
            let h = plate * (0.72 + 0.28 * flakes) + 0.06 * grit - 0.7;
            (h, plate * (0.7 + 0.3 * flakes), 0.75 + 0.5 * id)
        }
        BarkKind::Scaly => {
            let (f1, f2, id) = cells(at(1.5, s), seed);
            let scale = smoothstep(0.0, 0.3, f2 - f1);
            let h = scale * (0.5 + 0.5 * id) + 0.1 * grit - 0.5;
            (h, scale * (0.6 + 0.4 * id), 0.8 + 0.4 * id)
        }
        BarkKind::Papery => {
            // Dark lenticel dashes round the stem, peeling bands, and black
            // rough diamonds where the trunk is old.
            let (f1, _, id) = cells(
                Vec3::new(around.x / (s * 0.9), along / (s * 0.16), around.y / (s * 0.9)),
                seed,
            );
            let dash = 1.0 - smoothstep(0.16, 0.3, f1);
            let band = (perlin3(
                Vec3::new(around.x / (s * 4.0), along / (s * 0.5), around.y / (s * 4.0)),
                seed ^ 0x5,
            ) * 2.2)
                .fract()
                .abs();
            let (c1, c2, _) = cells(at(3.0, s * 1.5), seed ^ 0x19);
            let old = smoothstep(0.6, 1.0, mature + 0.35 * blotch) * (1.0 - smoothstep(0.05, 0.3, c2 - c1));
            let h = 0.25 * dash + 0.12 * band - 1.6 * old + 0.05 * grit;
            (
                h,
                (1.0 - 0.85 * dash) * (1.0 - old) * (0.9 + 0.1 * band),
                0.92 + 0.16 * id,
            )
        }
        BarkKind::Patchy => {
            let (f1, f2, id) = cells(at(1.8, s), seed);
            let (_, _, id2) = cells(at(1.5, s * 0.45), seed ^ 0x3);
            let level = ((id * 3.0).floor() + (id2 * 2.0).floor() * 0.5) / 3.0;
            let edge = smoothstep(0.0, 0.05, f2 - f1);
            (level * edge - 0.5 + 0.04 * grit, level * edge, 0.92 + 0.16 * id2)
        }
        BarkKind::Smooth => {
            let wrinkle = perlin3(
                Vec3::new(around.x / (s * 2.0), along / (s * 0.35), around.y / (s * 2.0)),
                seed,
            );
            let (_, _, id) = cells(at(1.2, s * 1.5), seed ^ 0x3);
            (
                0.5 * wrinkle + 0.15 * grit,
                0.6 + 0.3 * blotch + 0.2 * wrinkle,
                0.85 + 0.3 * id,
            )
        }
        BarkKind::Ridged => {
            let (f1, f2, id) = cells(at(14.0, s), seed);
            let ridge = smoothstep(0.0, 0.6, f2 - f1);
            (ridge + 0.12 * grit - 0.7, ridge, 0.85 + 0.3 * id)
        }
    };
    let depth = spec.depth * mature * (radius / spec.mature).clamp(0.25, 1.6);
    let old = spec.color2.lerp(spec.color, mix.clamp(0.0, 1.0)) * tone * (1.0 + 0.16 * blotch);
    let young = spec.twig * (1.0 + 0.15 * grit);
    (height * depth, young.lerp(old, smoothstep(0.0, 0.6, mature)))
}

#[cfg(test)]
mod tests {
    use super::super::species::Species;
    use super::*;

    #[test]
    fn bark_relief_is_bounded_and_ages_with_the_limb() {
        for name in super::super::species::NAMES {
            let spec = Species::named(name).bark;
            let mut deepest = 0.0f32;
            for i in 0..400 {
                let a = i as f32 * 0.37;
                let p = Vec2::new(wurld_core::math::cos(a), wurld_core::math::sin(a)) * 0.3;
                let (h, colour) = bark(&spec, p, i as f32 * 0.013, 0.3, 1);
                assert!(h.is_finite() && h.abs() <= spec.depth * 4.0, "{name}: {h}");
                assert!(colour.min_element() >= 0.0 && colour.max_element() < 1.5, "{name}");
                deepest = deepest.max(h.abs());
                let (twig, _) = bark(&spec, p * 0.01, i as f32 * 0.013, 0.003, 1);
                assert!(twig.abs() <= 0.001, "{name}: a twig has relief {twig}");
            }
            assert!(deepest > spec.depth * 0.2, "{name}: an old trunk is flat");
        }
    }
}
