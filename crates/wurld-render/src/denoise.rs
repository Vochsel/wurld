//! An edge-avoiding à-trous wavelet filter (after Dammertz et al. 2010, with
//! the local-variance edge stop of SVGF). It smooths lighting noise while the
//! auxiliary images hold the edges: albedo carries texture, normals carry
//! shape, depth carries silhouettes.

use crate::Frame;
use wurld_core::math::exp;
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

/// The length of a pixel's averaged normal under which what it shows is unresolved (leaves
/// smaller than the pixel), and over which it is one surface.
const UNRESOLVED_BELOW: f32 = 0.55;
const RESOLVED_ABOVE: f32 = 0.85;

fn rgb(p: [f32; 4]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Denoises `frame.beauty` in place, smoothing each pixel in proportion to `frame.variance`.
pub fn denoise(frame: &mut Frame, settings: &DenoiseSettings) {
    frame.beauty = filter(
        &frame.beauty,
        &frame.albedo,
        &frame.normal,
        &frame.depth,
        Some(&frame.variance),
        settings,
    );
    // What is left is far less uncertain; a second call must not smooth as much again.
    for v in &mut frame.variance {
        *v *= 0.05;
    }
}

/// Denoises `beauty` guided by the auxiliary images of the same size. Without the
/// renderer's own measure of noise, it is judged from the spread of each neighbourhood.
pub fn denoise_image(
    beauty: &Image,
    albedo: &Image,
    normal: &Image,
    depth: &[f32],
    settings: &DenoiseSettings,
) -> Image {
    filter(beauty, albedo, normal, depth, None, settings)
}

fn filter(
    beauty: &Image,
    albedo: &Image,
    normal: &Image,
    depth: &[f32],
    variance: Option<&[f32]>,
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
            // Against the second brightest neighbour: a pair of specks side by side goes too, and a
            // thin bright line (which has two bright neighbours) stays.
            let mut around = [0.0f32; 8];
            for (slot, (dx, dy)) in
                around
                    .iter_mut()
                    .zip([(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)])
            {
                *slot = luminance(source[at(x + dx, y + dy)]);
            }
            around.sort_by(f32::total_cmp);
            let peak = around[6];
            let own = luminance(source[at(x, y)]);
            let cap = peak * 1.6 + 0.02;
            if own > cap {
                light[at(x, y)] = source[at(x, y)] * (cap / own);
            }
        }
    }

    // The noise in each pixel's light, as a variance.
    let mut noise = vec![0.0f32; n];
    match variance {
        Some(variance) => {
            // The renderer measured it from few samples, so the measure is itself noisy: a
            // pixel whose samples happened to agree is not clean if its neighbours are not.
            // Take each pixel's own figure together with those around it.
            let demodulated: Vec<f32> = variance
                .iter()
                .zip(&albedos)
                .map(|(&v, &a)| {
                    let scale = luminance(a).max(0.03);
                    if v.is_finite() { v / (scale * scale) } else { 0.0 }
                })
                .collect();
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let mut sum = 0.0;
                    for (dy, wy) in [(-1, 0.25), (0, 0.5), (1, 0.25)] {
                        for (dx, wx) in [(-1, 0.25), (0, 0.5), (1, 0.25)] {
                            sum += demodulated[at(x + dx, y + dy)] * wx * wy;
                        }
                    }
                    noise[at(x, y)] = sum;
                }
            }
        }
        None => {
            let lum: Vec<f32> = light.iter().map(|&c| luminance(c)).collect();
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
                    noise[centre] = (sum2 / count - mean * mean).max(0.0);
                }
            }
        }
    }

    // A pixel's normal is the average over its samples: where it comes out short, the pixel
    // holds many small things facing all ways (far leaves, grass), and its normal and depth
    // are as much a matter of chance as its colour. Between two such pixels they stop nothing.
    let unresolved: Vec<f32> = normals
        .iter()
        .zip(depth)
        .map(|(n, d)| {
            if d.is_finite() {
                1.0 - ((n.length() - UNRESOLVED_BELOW) / (RESOLVED_ABOVE - UNRESOLVED_BELOW)).clamp(0.0, 1.0)
            } else {
                0.0
            }
        })
        .collect();

    const KERNEL: [f32; 5] = [1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0];
    let mut next = light.clone();
    let mut next_noise = noise.clone();
    for pass in 0..settings.iterations {
        let step = 1i32 << pass;
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let centre = at(x, y);
                let (c0, n0, d0, a0) = (light[centre], normals[centre], depth[centre], albedos[centre]);
                let l0 = luminance(c0);
                // Differences up to a few times the noise are noise; anything more is picture.
                let sigma = settings.strength * 3.0 * noise[centre].sqrt() + 1e-4 + 0.004 * l0;
                // A clean pixel is left as it is, without paying for its neighbourhood.
                if noise[centre].sqrt() < 0.004 * l0 + 1e-5 {
                    next[centre] = c0;
                    next_noise[centre] = noise[centre];
                    continue;
                }
                let mut sum = Vec3::ZERO;
                let (mut total, mut spread) = (0.0f32, 0.0f32);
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
                                let facing = facing * facing * facing * facing;
                                // Depth may change with slope; allow more for neighbours further away.
                                let allowed = 0.02 * d0.min(d1) * (1.0 + 0.5 * step as f32);
                                let shape = facing * exp(-(d0 - d1).abs() / allowed.max(1e-4));
                                let loose = unresolved[centre].min(unresolved[i]);
                                weight *= shape + (1.0 - shape) * loose;
                            }
                            let da = a0 - albedos[i];
                            weight *= exp(-da.length_squared() / 0.02);
                            weight *= exp(-(l0 - luminance(light[i])).abs() / sigma);
                        }
                        sum += light[i] * weight;
                        spread += noise[i] * weight * weight;
                        total += weight;
                    }
                }
                next[centre] = sum / total;
                // An average of noisy pixels is less noisy, so later passes stop sooner at edges.
                next_noise[centre] = spread / (total * total);
            }
        }
        std::mem::swap(&mut light, &mut next);
        std::mem::swap(&mut noise, &mut next_noise);
    }

    let mut out = beauty.clone();
    for ((p, c), a) in out.pixels.iter_mut().zip(&light).zip(&albedos) {
        let c = *c * *a;
        *p = [c.x, c.y, c.z, p[3]];
    }
    restore_edges(&mut out, &albedos, &normals);
    out
}

/// Puts back the antialiasing of edges. A pixel that an edge crosses holds part of each
/// side, and its albedo and normal images say how much: they are averages over the pixel.
/// The filter cannot keep that mix (it pulls the pixel towards one side, which leaves
/// stair-steps), so such a pixel is rebuilt here from the filtered pixels on either side
/// of it, in the proportion its own albedo and normal show.
fn restore_edges(out: &mut Image, albedos: &[Vec3], normals: &[Vec3]) {
    let (w, h) = (out.width as usize, out.height as usize);
    if w < 3 || h < 3 {
        return;
    }
    const PAIRS: [(i32, i32); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];
    let apart = |i: usize, j: usize| {
        (albedos[i] - albedos[j]).length_squared() + 0.35 * (normals[i] - normals[j]).length_squared()
    };
    let source = out.pixels.clone();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            // The pair of opposite neighbours this pixel lies most exactly between.
            let mut best: Option<(f32, f32, usize, usize)> = None;
            for (dx, dy) in PAIRS {
                let a = (y as i32 + dy) as usize * w + (x as i32 + dx) as usize;
                let b = (y as i32 - dy) as usize * w + (x as i32 - dx) as usize;
                let across = apart(a, b);
                if across < 0.03 {
                    continue;
                }
                let along = |u: Vec3, v: Vec3, p: Vec3| (p - v).dot(u - v);
                let share = ((along(albedos[a], albedos[b], albedos[i])
                    + 0.35 * along(normals[a], normals[b], normals[i]))
                    / across)
                    .clamp(0.0, 1.0);
                let miss = (albedos[i] - albedos[b].lerp(albedos[a], share)).length_squared()
                    + 0.35 * (normals[i] - normals[b].lerp(normals[a], share)).length_squared();
                let score = miss / across;
                if best.is_none_or(|(s, ..)| score < s) {
                    best = Some((score, share, a, b));
                }
            }
            if let Some((score, share, a, b)) = best
                && score < 0.03
                && share > 0.06
                && share < 0.94
            {
                let c = rgb(source[b]).lerp(rgb(source[a]), share);
                out.pixels[i] = [c.x, c.y, c.z, out.pixels[i][3]];
            }
        }
    }
}

/// The finished picture of the frame before, for steadying the next one.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    pub beauty: Image,
    pub depth: Vec<f32>,
}

impl History {
    pub fn of(frame: &Frame) -> Self {
        Self {
            beauty: frame.beauty.clone(),
            depth: frame.depth.clone(),
        }
    }
}

/// Steadies a (denoised) picture of a film with the picture before it, so what the denoiser
/// leaves does not shimmer from frame to frame. Each pixel looks up where its surface was a
/// frame ago, by `motion` times `motion_scale` (the frame interval over the time the
/// motion image covers), and takes `blend` of what it finds there, unless the surface was
/// hidden then or looks different now. `depth` and `motion` are the frame's own images.
pub fn reproject(
    beauty: &mut Image,
    depth: &[f32],
    motion: &[[f32; 2]],
    history: &History,
    motion_scale: f32,
    blend: f32,
) {
    let (w, h) = (beauty.width as usize, beauty.height as usize);
    if history.beauty.width as usize != w
        || history.beauty.height as usize != h
        || blend <= 0.0
        || depth.len() != w * h
        || motion.len() != w * h
        || history.depth.len() != w * h
    {
        return;
    }
    let current = beauty.clone();
    let at = |x: i32, y: i32| (y.clamp(0, h as i32 - 1) as usize) * w + x.clamp(0, w as i32 - 1) as usize;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let near = depth[i];
            // The sky has no motion of its own in the motion image, and little noise.
            if !near.is_finite() {
                continue;
            }
            let [mx, my] = motion[i];
            // Where something blurs past something else, neighbours follow one or the other at
            // random, and mixing the two would leave a dotted edge. Such places go without.
            let mut apart = 0.0f32;
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let m = motion[at(x as i32 + dx, y as i32 + dy)];
                    apart = apart.max((m[0] - mx).abs().max((m[1] - my).abs()));
                }
            }
            let together = 1.0 - ((apart * motion_scale.abs() - 0.35) / 0.9).clamp(0.0, 1.0);
            if together <= 0.0 {
                continue;
            }
            let (px, py) = (x as f32 - mx * motion_scale, y as f32 - my * motion_scale);
            if px < 0.0 || py < 0.0 || px > (w - 1) as f32 || py > (h - 1) as f32 {
                continue;
            }
            let (x0, y0) = (px.floor() as i32, py.floor() as i32);
            let (tx, ty) = (px - x0 as f32, py - y0 as f32);
            // Each of the four pixels around the old place counts if it showed the same surface.
            let mut sum = Vec3::ZERO;
            let mut total = 0.0;
            for (dx, dy, weight) in [
                (0, 0, (1.0 - tx) * (1.0 - ty)),
                (1, 0, tx * (1.0 - ty)),
                (0, 1, (1.0 - tx) * ty),
                (1, 1, tx * ty),
            ] {
                let j = at(x0 + dx, y0 + dy);
                let then = history.depth[j];
                if weight <= 0.0 || !then.is_finite() || (then - near).abs() > 0.08 * near.max(then) {
                    continue;
                }
                sum += rgb(history.beauty.pixels[j]) * weight;
                total += weight;
            }
            if total < 0.3 {
                continue;
            }
            let mut old = sum / total;
            // Keep the old colour within what this frame shows around the pixel, a little
            // loosened: that lets noise average out and stops anything from trailing behind. Two
            // pixels each way, since what a denoiser leaves in hair is blotches wider than one.
            let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let c = rgb(current.pixels[at(x as i32 + dx, y as i32 + dy)]);
                    low = low.min(c);
                    high = high.max(c);
                }
            }
            let slack = (high - low) * 0.25 + Vec3::splat(1e-4);
            let kept = old.clamp(low - slack, high + slack);
            let now = rgb(current.pixels[i]);
            // Far outside that range, it was something else: an eyelid where the eye is now.
            let strange = (old - kept).abs().max_element() / (now.max_element() + 0.05);
            let same = 1.0 - ((strange - 0.05) / 0.25).clamp(0.0, 1.0);
            old = kept;
            let c = now.lerp(old, blend.min(0.95) * total.min(1.0) * together * same);
            let p = &mut beauty.pixels[i];
            *p = [c.x, c.y, c.z, p[3]];
        }
    }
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

    #[test]
    fn the_frame_before_steadies_a_still_picture_and_follows_a_moving_one() {
        let (w, h) = (32u32, 16u32);
        let mut rng = Rng::new(3);
        let picture = |shift: u32, rng: &mut Rng| Image {
            width: w,
            height: h,
            pixels: (0..w * h)
                .map(|i| {
                    let x = (i % w + w - shift) % w;
                    let v = if x < 16 { 0.2 } else { 0.8 } + rng.range(-0.05, 0.05);
                    [v, v, v, 1.0]
                })
                .collect(),
        };
        let depth = vec![5.0f32; (w * h) as usize];
        let spread = |image: &Image| {
            let column: Vec<f32> = (0..h).map(|y| image.pixels[(y * w + 4) as usize][0]).collect();
            let mean = column.iter().sum::<f32>() / h as f32;
            column.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / h as f32
        };
        // Still: the noise of two frames averages.
        let before = picture(0, &mut rng);
        let mut now = picture(0, &mut rng);
        let noisy = spread(&now);
        let history = History {
            beauty: before,
            depth: depth.clone(),
        };
        reproject(&mut now, &depth, &vec![[0.0, 0.0]; depth.len()], &history, 1.0, 0.6);
        assert!(spread(&now) < noisy * 0.75, "{} against {noisy}", spread(&now));
        // Moving 3 pixels a frame: the edge is where this frame has it, not where it was.
        let mut now = picture(3, &mut rng);
        reproject(&mut now, &depth, &vec![[3.0, 0.0]; depth.len()], &history, 1.0, 0.6);
        assert!(
            now.pixels[17][0] < 0.3 && now.pixels[20][0] > 0.7,
            "{:?}",
            &now.pixels[16..21]
        );
        // Something that was hidden a frame ago takes nothing from then.
        let mut now = picture(0, &mut rng);
        let kept = now.clone();
        reproject(
            &mut now,
            &vec![9.0; depth.len()],
            &vec![[0.0, 0.0]; depth.len()],
            &history,
            1.0,
            0.6,
        );
        assert_eq!(now, kept);
    }

    #[test]
    fn edges_keep_their_antialiasing() {
        // A dark surface on the left and a bright one on the right; the middle column is
        // crossed by the edge and holds 30% of the right side, in colour and in albedo.
        let (w, h) = (9u32, 5u32);
        let image = |left: f32, right: f32| Image {
            width: w,
            height: h,
            pixels: (0..w * h)
                .map(|i| {
                    let v = match i % w {
                        0..4 => left,
                        4 => left + (right - left) * 0.3,
                        _ => right,
                    };
                    [v, v, v, 1.0]
                })
                .collect(),
        };
        let albedo = image(0.2, 0.8);
        let albedos: Vec<Vec3> = albedo.pixels.iter().map(|&p| rgb(p)).collect();
        let normals = vec![Vec3::Z; (w * h) as usize];
        // The filter has pulled the edge column to the left side: a stair-step.
        let mut out = image(0.1, 2.0);
        for y in 0..h {
            out.pixels[(y * w + 4) as usize] = [0.1, 0.1, 0.1, 1.0];
        }
        restore_edges(&mut out, &albedos, &normals);
        let mixed = out.pixels[(2 * w + 4) as usize][0];
        assert!((mixed - (0.1 + 1.9 * 0.3)).abs() < 0.02, "{mixed}");
        assert_eq!(out.pixels[(2 * w + 2) as usize][0], 0.1, "flat areas are untouched");
        assert_eq!(out.pixels[(2 * w + 6) as usize][0], 2.0);
    }

    /// A still, grey picture whose left half was grey a frame ago and whose right half was red.
    fn steadied(motion: &[[f32; 2]]) -> Image {
        let mut now = Image::new(16, 4);
        let mut then = Image::new(16, 4);
        for i in 0..64 {
            now.pixels[i] = [0.5, 0.5, 0.5, 1.0];
            let noisy = if i % 16 < 8 { 0.46 } else { 0.0 };
            then.pixels[i] = [0.46, noisy, noisy, 1.0];
        }
        // A little contrast, so that the noise counts as the same surface.
        now.pixels[33] = [0.42, 0.42, 0.42, 1.0];
        let history = History {
            beauty: then,
            depth: vec![2.0; 64],
        };
        reproject(&mut now, &[2.0; 64], motion, &history, 1.0, 0.6);
        now
    }

    #[test]
    fn history_steadies_a_surface_and_not_what_was_hidden() {
        let out = steadied(&[[0.0; 2]; 64]);
        assert!(out.pixels[18][0] < 0.49, "{:?}", out.pixels[18]);
        assert_eq!(out.pixels[28], [0.5, 0.5, 0.5, 1.0]);
    }

    #[test]
    fn blurred_edges_take_no_history() {
        let motion: Vec<[f32; 2]> = (0..64).map(|i| [if i % 2 == 0 { 3.0 } else { 0.0 }, 0.0]).collect();
        assert_eq!(steadied(&motion).pixels[18], [0.5, 0.5, 0.5, 1.0]);
    }
}
