//! An edge-avoiding à-trous wavelet filter (after Dammertz et al. 2010, with
//! the local-variance edge stop of SVGF). It smooths lighting noise while the
//! auxiliary images hold the edges: albedo carries texture, normals carry
//! shape, depth carries silhouettes.

use crate::Frame;
use wurld_core::math::{exp, pow};
use wurld_core::{Image, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DenoiseSettings {
    /// 1 is the usual amount; lower keeps more grain, higher smooths more.
    pub strength: f32,
    /// Passes, each reaching twice as far: 5 covers 61 pixels.
    pub iterations: u32,
}

impl Default for DenoiseSettings {
    fn default() -> Self {
        Self {
            strength: 1.0,
            iterations: 5,
        }
    }
}

fn rgb(p: [f32; 4]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Denoises `frame.beauty` in place.
pub fn denoise(frame: &mut Frame, settings: &DenoiseSettings) {
    frame.beauty = denoise_image(&frame.beauty, &frame.albedo, &frame.normal, &frame.depth, settings);
}

/// Denoises `beauty` guided by the auxiliary images of the same size.
pub fn denoise_image(
    beauty: &Image,
    albedo: &Image,
    normal: &Image,
    depth: &[f32],
    settings: &DenoiseSettings,
) -> Image {
    let (w, h) = (beauty.width as usize, beauty.height as usize);
    let n = w * h;
    if settings.strength <= 0.0 || settings.iterations == 0 || n == 0 {
        return beauty.clone();
    }
    let albedos: Vec<Vec3> = albedo.pixels.iter().map(|&p| rgb(p).max(Vec3::splat(0.03))).collect();
    let normals: Vec<Vec3> = normal.pixels.iter().map(|&p| rgb(p)).collect();
    // Filter the light alone: dividing out the surface colour keeps texture out of harm's way.
    let mut light: Vec<Vec3> = beauty.pixels.iter().zip(&albedos).map(|(&p, &a)| rgb(p) / a).collect();

    // Speckles far brighter than everything around them would smear into blobs; cap them first.
    let at = |x: i32, y: i32| (y.clamp(0, h as i32 - 1) as usize) * w + x.clamp(0, w as i32 - 1) as usize;
    let source = light.clone();
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let mut peak = 0.0f32;
            for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                peak = peak.max(luminance(source[at(x + dx, y + dy)]));
            }
            let own = luminance(source[at(x, y)]);
            let cap = peak * 1.5 + 0.02;
            if own > cap {
                light[at(x, y)] = source[at(x, y)] * (cap / own);
            }
        }
    }

    // Noise level around each pixel, from the spread of its neighbourhood.
    let lum: Vec<f32> = light.iter().map(|&c| luminance(c)).collect();
    let mut spread = vec![0.0f32; n];
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let (mut sum, mut sum2, mut count) = (0.0f32, 0.0f32, 0.0f32);
            let centre = at(x, y);
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let i = at(x + dx, y + dy);
                    // Only neighbours on the same surface say anything about its noise.
                    if normals[i].dot(normals[centre]) < 0.9 && normals[centre] != Vec3::ZERO {
                        continue;
                    }
                    sum += lum[i];
                    sum2 += lum[i] * lum[i];
                    count += 1.0;
                }
            }
            let mean = sum / count;
            spread[centre] = (sum2 / count - mean * mean).max(0.0).sqrt();
        }
    }

    const KERNEL: [f32; 5] = [1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0];
    let mut next = light.clone();
    for pass in 0..settings.iterations {
        let step = 1i32 << pass;
        // Later passes trust colour differences less, or large blurs would cross soft shadow edges.
        let colour_scale = settings.strength * 2.2 * pow(0.6, pass as f32);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let centre = at(x, y);
                let (c0, n0, d0, a0) = (light[centre], normals[centre], depth[centre], albedos[centre]);
                let l0 = luminance(c0);
                let sigma = colour_scale * spread[centre] + 1e-3 + 0.02 * l0;
                let mut sum = Vec3::ZERO;
                let mut total = 0.0f32;
                for (ky, wy) in KERNEL.iter().enumerate() {
                    for (kx, wx) in KERNEL.iter().enumerate() {
                        let (sx, sy) = (x + (kx as i32 - 2) * step, y + (ky as i32 - 2) * step);
                        if sx < 0 || sy < 0 || sx >= w as i32 || sy >= h as i32 {
                            continue;
                        }
                        let i = sy as usize * w + sx as usize;
                        let mut weight = wx * wy;
                        if i != centre {
                            let (d1, n1) = (depth[i], normals[i]);
                            if d0.is_finite() != d1.is_finite() {
                                continue;
                            }
                            if d0.is_finite() {
                                let facing = n0.dot(n1).max(0.0);
                                let facing = facing * facing;
                                let facing = facing * facing;
                                weight *= facing * facing * facing * facing;
                                // Depth may change with slope; allow more for neighbours further away.
                                let allowed = 0.02 * d0.min(d1) * (1.0 + 0.5 * step as f32);
                                weight *= exp(-(d0 - d1).abs() / allowed.max(1e-4));
                            }
                            let da = a0 - albedos[i];
                            weight *= exp(-da.length_squared() / 0.02);
                            weight *= exp(-(l0 - luminance(light[i])).abs() / sigma);
                        }
                        sum += light[i] * weight;
                        total += weight;
                    }
                }
                next[centre] = sum / total;
            }
        }
        std::mem::swap(&mut light, &mut next);
    }

    let mut out = beauty.clone();
    for ((p, c), a) in out.pixels.iter_mut().zip(&light).zip(&albedos) {
        let c = *c * *a;
        *p = [c.x, c.y, c.z, p[3]];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Rng;

    /// Two flat walls meeting at a vertical edge, the left lit twice as brightly, plus noise.
    fn noisy() -> (Image, Image, Image, Vec<f32>, Image) {
        let (w, h) = (48u32, 32u32);
        let mut rng = Rng::new(8);
        let (mut beauty, mut albedo, mut normal, mut clean) =
            (Image::new(w, h), Image::new(w, h), Image::new(w, h), Image::new(w, h));
        let mut depth = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let left = x < w / 2;
                let tile = if (x / 4 + y / 4) % 2 == 0 { 0.8 } else { 0.3 };
                let level = if left { 1.0 } else { 0.5 };
                let noise = 1.0 + 0.5 * (rng.f32() - 0.5);
                beauty.set(
                    x,
                    y,
                    [tile * level * noise, tile * level * noise, tile * level * noise, 1.0],
                );
                clean.set(x, y, [tile * level, tile * level, tile * level, 1.0]);
                albedo.set(x, y, [tile, tile, tile, 1.0]);
                let n = if left { Vec3::X } else { Vec3::Z };
                normal.set(x, y, [n.x, n.y, n.z, 1.0]);
                depth.push(5.0);
            }
        }
        (beauty, albedo, normal, depth, clean)
    }

    fn error(a: &Image, b: &Image) -> f32 {
        let sum: f32 = a
            .pixels
            .iter()
            .zip(&b.pixels)
            .map(|(p, q)| (p[0] - q[0]) * (p[0] - q[0]))
            .sum();
        (sum / a.pixels.len() as f32).sqrt()
    }

    #[test]
    fn removes_noise_and_keeps_edges_and_texture() {
        let (beauty, albedo, normal, depth, clean) = noisy();
        let out = denoise_image(&beauty, &albedo, &normal, &depth, &DenoiseSettings::default());
        let (before, after) = (error(&beauty, &clean), error(&out, &clean));
        assert!(after < before * 0.3, "error went from {before} to {after}");
        // The lighting edge between the walls is still a step.
        let (a, b) = (
            out.get(22, 2)[0] / albedo.get(22, 2)[0],
            out.get(25, 2)[0] / albedo.get(25, 2)[0],
        );
        assert!((a / b - 2.0).abs() < 0.15, "{a} / {b}");
        // And so is the tile pattern.
        assert!((out.get(1, 1)[0] / out.get(5, 1)[0] - 0.8 / 0.3).abs() < 0.2);
    }

    #[test]
    fn leaves_a_clean_image_and_zero_strength_alone() {
        let (beauty, albedo, normal, depth, clean) = noisy();
        let again = denoise_image(&clean, &albedo, &normal, &depth, &DenoiseSettings::default());
        assert!(error(&again, &clean) < 0.004);
        let off = DenoiseSettings {
            strength: 0.0,
            ..Default::default()
        };
        assert_eq!(denoise_image(&beauty, &albedo, &normal, &depth, &off), beauty);
    }
}
