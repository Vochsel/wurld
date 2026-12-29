//! Light under the skin: a random walk through a uniform medium.
//!
//! The surface colour and scatter radius are turned into the medium's
//! properties with the fit of Chiang, Kutz and Burley 2016, "Practical and
//! Controllable Subsurface Scattering for Production Path Tracing". A walk is
//! traced through the real mesh, so ears and noses glow where they are thin.

use std::f32::consts::PI;
use wurld_core::Vec3;
use wurld_core::math::{cos, exp, ln, sin};

/// The medium under a point of skin.
#[derive(Clone, Copy, Debug)]
pub struct Medium {
    /// Single-scattering albedo and extinction per colour channel.
    pub albedo: Vec3,
    pub extinction: Vec3,
}

fn exp3(v: Vec3) -> Vec3 {
    Vec3::new(exp(v.x), exp(v.y), exp(v.z))
}

impl Medium {
    /// The medium that looks like `color` from outside, with light travelling
    /// `radius` (in the scene's units).
    pub fn new(color: Vec3, radius: Vec3) -> Self {
        let a = color.clamp(Vec3::splat(0.001), Vec3::splat(0.999));
        let albedo = Vec3::ONE - exp3(a * -5.09406 + a * a * 2.61188 - a * a * a * 4.31805);
        let s = Vec3::splat(1.9) - a + (a - 0.8) * (a - 0.8) * 3.5;
        Self {
            albedo,
            extinction: Vec3::ONE / (radius.max(Vec3::splat(1e-6)) * s),
        }
    }
}

fn channel(v: Vec3, i: usize) -> f32 {
    [v.x, v.y, v.z][i]
}

/// Walks from `origin` under a surface with the outward normal `normal`.
///
/// `trace(origin, direction, limit)` returns the distance to the inside of the
/// surface if it is nearer than `limit`, with whatever the caller wants to know
/// about that point. The result is that point, where the light comes out, and
/// the share of each colour that got there.
pub fn walk<T>(
    medium: &Medium,
    origin: Vec3,
    normal: Vec3,
    max_steps: usize,
    mut random: impl FnMut() -> f32,
    mut trace: impl FnMut(Vec3, Vec3, f32) -> Option<(f32, T)>,
) -> Option<(Vec3, T, Vec3)> {
    // Enter with a cosine distribution about the inward normal.
    let (r, a) = (random().sqrt(), 2.0 * PI * random());
    let (t, b) = normal.any_orthonormal_pair();
    let mut dir = (t * (r * cos(a)) + b * (r * sin(a)) - normal * (1.0 - r * r).max(0.0).sqrt()).normalize();
    let mut p = origin;
    let mut weight = Vec3::ONE;
    for step in 0..max_steps {
        // Choose the colour that sets the step length by what it still carries.
        let share = weight * medium.albedo + Vec3::splat(1e-6);
        let chance = share / (share.x + share.y + share.z);
        let pick = random();
        let c = if pick < chance.x {
            0
        } else if pick < chance.x + chance.y {
            1
        } else {
            2
        };
        let length = -ln((1.0 - random()).max(1e-7)) / channel(medium.extinction, c);
        let hit = trace(p, dir, length);
        let far = hit.as_ref().map_or(length, |h| h.0);
        let through = exp3(medium.extinction * -far);
        if let Some((_, at)) = hit {
            weight *= through / chance.dot(through).max(1e-20);
            return Some((p + dir * far, at, weight));
        }
        let density = medium.extinction * through;
        weight *= medium.albedo * density / chance.dot(density).max(1e-20);
        p += dir * far;
        let z = 2.0 * random() - 1.0;
        let a = 2.0 * PI * random();
        let r = (1.0 - z * z).max(0.0).sqrt();
        dir = Vec3::new(r * cos(a), r * sin(a), z);
        if step > 6 {
            let keep = weight.max_element().min(1.0);
            if random() >= keep {
                return None;
            }
            weight /= keep;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Rng;

    #[test]
    fn a_flat_slab_comes_out_the_colour_asked_for() {
        let want = Vec3::new(0.8, 0.5, 0.25);
        let medium = Medium::new(want, Vec3::new(1.0, 0.4, 0.2));
        let mut rng = Rng::new(3);
        let n = 40_000;
        let mut sum = Vec3::ZERO;
        for _ in 0..n {
            // The surface is the plane y = 0 and the solid is below it.
            let plane = |o: Vec3, d: Vec3, far: f32| (d.y > 0.0 && -o.y / d.y < far).then(|| (-o.y / d.y, ()));
            if let Some((_, _, w)) = walk(&medium, Vec3::ZERO, Vec3::Y, 1024, || rng.f32(), plane) {
                sum += w;
            }
        }
        let got = sum / n as f32;
        assert!((got - want).abs().max_element() < 0.05, "asked for {want}, got {got}");
    }
}
