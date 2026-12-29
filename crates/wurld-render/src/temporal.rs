//! Steadies the frames of a film by sharing samples between neighbouring frames, before the
//! picture is denoised. A film is rendered offline, so a frame may borrow from the frames
//! after it as well as those before: every frame is the average of a window around it, each
//! neighbour looked up where the frame's own motion image says the surface is then.
//!
//! Nothing is rejected for being at another depth or on another object, because in foliage
//! the surface under a pixel is itself a matter of chance. A neighbour counts in a pixel if
//! the two pictures agree there once both are blurred a little, to within the noise the
//! renderer measured; and what the neighbours bring is kept within the spread of colours the
//! frame itself shows around the pixel, so nothing trails behind what moves.

use crate::Frame;
use wurld_core::{Image, Vec3};

/// A raw (not yet denoised) frame with what the filter compares: itself and its albedo,
/// each blurred over five pixels, and its measured noise.
#[derive(Clone, Debug)]
pub struct TemporalFrame {
    width: u32,
    height: u32,
    beauty: Vec<Vec3>,
    albedo: Vec<Vec3>,
    normal: Vec<Vec3>,
    depth: Vec<f32>,
    motion: Vec<[f32; 2]>,
    object_id: Vec<i32>,
    material_id: Vec<i32>,
    variance: Vec<f32>,
    soft: Vec<Vec3>,
    soft_albedo: Vec<Vec3>,
    /// Variance of `soft`'s brightness.
    soft_noise: Vec<f32>,
}

/// How far the measured noise is trusted when two blurred pictures are compared. A blur over
/// five pixels leaves 0.075 of a pixel's variance; few samples measure too little of it.
const SOFT_NOISE: f32 = 0.15;
/// Blurred pictures that differ by up to this many standard deviations of their noise agree;
/// by three times as much they do not.
const AGREE: f32 = 2.0;
/// And by this share of their brightness, whatever the noise.
const AGREE_LEVEL: f32 = 0.04;
/// How far outside the spread of its neighbourhood (in standard deviations) a pixel may take
/// what other frames bring.
const SPREAD: f32 = 2.5;
/// And how far from its own value, in standard deviations of its own noise. Both are wide:
/// the pixel's own value is the noisiest thing here, and a bound that follows it closely
/// would put its noise back into the average.
const OWN_NOISE: f32 = 3.0;
/// A neighbour is looked up along a straight line, at the speed the motion image gives. If
/// what is found there moves differently, the line was not the path: by this many pixels of
/// likely error the neighbour counts for a third.
const PATH_ERROR: f32 = 1.0;

fn rgb(p: [f32; 4]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// A 5 x 5 binomial blur, edges repeated.
fn blur<T>(source: &[T], w: usize, h: usize) -> Vec<T>
where
    T: Copy + std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>,
{
    const KERNEL: [f32; 5] = [1.0 / 16.0, 1.0 / 4.0, 3.0 / 8.0, 1.0 / 4.0, 1.0 / 16.0];
    let pass = |source: &[T], along_x: bool| -> Vec<T> {
        let mut out = Vec::with_capacity(source.len());
        for y in 0..h {
            for x in 0..w {
                let at = |k: usize| {
                    let d = k as isize - 2;
                    if along_x {
                        y * w + (x as isize + d).clamp(0, w as isize - 1) as usize
                    } else {
                        (y as isize + d).clamp(0, h as isize - 1) as usize * w + x
                    }
                };
                let mut sum = source[at(0)] * KERNEL[0];
                for (k, weight) in KERNEL.iter().enumerate().skip(1) {
                    sum = sum + source[at(k)] * *weight;
                }
                out.push(sum);
            }
        }
        out
    };
    pass(&pass(source, true), false)
}

impl TemporalFrame {
    pub fn new(frame: Frame) -> Self {
        let (w, h) = (frame.width as usize, frame.height as usize);
        let beauty: Vec<Vec3> = frame.beauty.pixels.iter().map(|&p| rgb(p)).collect();
        let albedo: Vec<Vec3> = frame.albedo.pixels.iter().map(|&p| rgb(p)).collect();
        let normal: Vec<Vec3> = frame.normal.pixels.iter().map(|&p| rgb(p)).collect();
        let variance: Vec<f32> = frame
            .variance
            .iter()
            .map(|&v| if v.is_finite() { v.max(0.0) } else { 0.0 })
            .collect();
        Self {
            width: frame.width,
            height: frame.height,
            soft: blur(&beauty, w, h),
            soft_albedo: blur(&albedo, w, h),
            soft_noise: blur(&variance, w, h).iter().map(|&v| v * SOFT_NOISE).collect(),
            beauty,
            albedo,
            normal,
            depth: frame.depth,
            motion: frame.motion,
            object_id: frame.object_id,
            material_id: frame.material_id,
            variance,
        }
    }

    /// The frame as it was rendered.
    pub fn frame(&self) -> Frame {
        let image = |colours: &[Vec3]| Image {
            width: self.width,
            height: self.height,
            pixels: colours.iter().map(|c| [c.x, c.y, c.z, 1.0]).collect(),
        };
        Frame {
            width: self.width,
            height: self.height,
            beauty: image(&self.beauty),
            albedo: image(&self.albedo),
            normal: image(&self.normal),
            depth: self.depth.clone(),
            motion: self.motion.clone(),
            object_id: self.object_id.clone(),
            material_id: self.material_id.clone(),
            variance: self.variance.clone(),
        }
    }
}

/// Four pixels and their weights around a place between pixels; `None` outside the picture.
fn corners(px: f32, py: f32, w: usize, h: usize) -> Option<[(usize, f32); 4]> {
    if !(px >= 0.0 && py >= 0.0 && px <= (w - 1) as f32 && py <= (h - 1) as f32) {
        return None;
    }
    let (x0, y0) = (px.floor() as usize, py.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (px - x0 as f32, py - y0 as f32);
    Some([
        (y0 * w + x0, (1.0 - tx) * (1.0 - ty)),
        (y0 * w + x1, tx * (1.0 - ty)),
        (y1 * w + x0, (1.0 - tx) * ty),
        (y1 * w + x1, tx * ty),
    ])
}

fn fetch(image: &[Vec3], at: &[(usize, f32); 4]) -> Vec3 {
    at.iter().fold(Vec3::ZERO, |sum, &(i, weight)| sum + image[i] * weight)
}

fn fetch1(image: &[f32], at: &[(usize, f32); 4]) -> f32 {
    at.iter().map(|&(i, weight)| image[i] * weight).sum()
}

/// The frame `centre` with the samples of its neighbours added where they show the same
/// thing. `others` are frames of the same shot, each with how many frames after `centre` it
/// is (negative for before); `reach` is the furthest of them that counts; `motion_scale` is
/// the frame interval over the time the motion image covers. The result is a raw frame with
/// less noise, and says so in its `variance`: denoise it next. Depth, motion and ids are the
/// centre's own.
pub fn accumulate(centre: &TemporalFrame, others: &[(i32, &TemporalFrame)], reach: u32, motion_scale: f32) -> Frame {
    let mut out = centre.frame();
    let (w, h) = (out.width as usize, out.height as usize);
    let n = w * h;
    let usable: Vec<(i32, &TemporalFrame)> = others
        .iter()
        .filter(|(offset, other)| {
            *offset != 0 && offset.unsigned_abs() <= reach && other.width as usize == w && other.height as usize == h
        })
        .copied()
        .collect();
    if usable.is_empty() || n == 0 || centre.motion.len() != n {
        return out;
    }
    let motion = &centre.motion;
    // The spread of colours around each pixel, and each pixel's noise with its neighbours'.
    let squares: Vec<Vec3> = centre.beauty.iter().map(|&c| c * c).collect();
    let deviation: Vec<Vec3> = blur(&squares, w, h)
        .iter()
        .zip(&centre.soft)
        .map(|(&s, &m)| {
            let v = (s - m * m).max(Vec3::ZERO);
            Vec3::new(v.x.sqrt(), v.y.sqrt(), v.z.sqrt())
        })
        .collect();
    let at = |x: i32, y: i32| (y.clamp(0, h as i32 - 1) as usize) * w + x.clamp(0, w as i32 - 1) as usize;
    let pixel = |x: u32, y: u32| -> ([f32; 4], [f32; 4], [f32; 4], f32) {
        let i = y as usize * w + x as usize;
        let [mx, my] = motion[i];
        // Where something blurs past something else, neighbouring pixels follow one or the
        // other at random: there the motion image says nothing sure about the frames around.
        let mut apart = 0.0f32;
        for dy in -2..=2 {
            for dx in -2..=2 {
                let m = motion[at(x as i32 + dx, y as i32 + dy)];
                apart = apart.max((m[0] - mx).abs().max((m[1] - my).abs()));
            }
        }
        let own = centre.beauty[i];
        let level = luminance(centre.soft[i]);
        let (mut sum, mut sum_albedo, mut sum_normal) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
        let (mut total, mut noise) = (0.0f32, 0.0f32);
        for &(offset, other) in &usable {
            let step = offset as f32 * motion_scale;
            let together = 1.0 - ((apart * step.abs() - 0.35) / 0.9).clamp(0.0, 1.0);
            if together <= 0.0 {
                continue;
            }
            let Some(place) = corners(x as f32 + mx * step, y as f32 + my * step, w, h) else {
                continue;
            };
            // Half the difference in speed, over the time between, is how far off a path of
            // steady acceleration ends.
            let there = place.iter().fold([0.0f32; 2], |sum, &(j, weight)| {
                [
                    sum[0] + other.motion[j][0] * weight,
                    sum[1] + other.motion[j][1] * weight,
                ]
            });
            let error = 0.5 * step.abs() * (there[0] - mx).hypot(there[1] - my) / PATH_ERROR;
            let on_path = 1.0 / (1.0 + 2.0 * error * error);
            let allowed = AGREE * (centre.soft_noise[i] + fetch1(&other.soft_noise, &place)).sqrt()
                + AGREE_LEVEL * (level + 0.02);
            let differs = (centre.soft[i] - fetch(&other.soft, &place)).abs().max_element() / allowed;
            let same_light = (1.5 - 0.5 * differs).clamp(0.0, 1.0);
            let surface = (centre.soft_albedo[i] - fetch(&other.soft_albedo, &place))
                .abs()
                .max_element();
            let same_surface = 1.0 - ((surface - 0.05) / 0.15).clamp(0.0, 1.0);
            // A frame further away in time counts for less, evenly down to nothing one past
            // the reach, so a take enters and leaves the averages around it by degrees.
            let nearness = 1.0 - offset.unsigned_abs() as f32 / (reach + 1) as f32;
            let weight = nearness * together * on_path * same_light * same_surface;
            if weight <= 0.0 {
                continue;
            }
            sum += fetch(&other.beauty, &place) * weight;
            sum_albedo += fetch(&other.albedo, &place) * weight;
            sum_normal += fetch(&other.normal, &place) * weight;
            noise += fetch1(&other.variance, &place) * weight * weight;
            total += weight;
        }
        let (albedo, normal) = (centre.albedo[i], centre.normal[i]);
        if total <= 0.0 {
            return (
                [own.x, own.y, own.z, 1.0],
                [albedo.x, albedo.y, albedo.z, 1.0],
                [normal.x, normal.y, normal.z, 1.0],
                centre.variance[i],
            );
        }
        // What the others bring stays within what this frame shows around the pixel: its
        // neighbourhood's spread, and the pixel itself give or take its noise, so that a
        // twig one pixel wide keeps its history against the sky.
        let brought = sum / total;
        let reach = deviation[i] * SPREAD + Vec3::splat(1e-4);
        let tint = (centre.soft[i] / level.max(1e-4)).min(Vec3::splat(4.0));
        let give = tint * (OWN_NOISE * (centre.soft_noise[i] / SOFT_NOISE).sqrt());
        let low = (centre.soft[i] - reach).min(own - give);
        let high = (centre.soft[i] + reach).max(own + give);
        let brought = brought.clamp(low, high);
        let scale = 1.0 / (1.0 + total);
        let c = (own + brought * total) * scale;
        let albedo = (albedo + sum_albedo) * scale;
        let normal = (normal + sum_normal) * scale;
        (
            [c.x, c.y, c.z, 1.0],
            [albedo.x, albedo.y, albedo.z, 1.0],
            [normal.x, normal.y, normal.z, 1.0],
            (centre.variance[i] + noise) * scale * scale,
        )
    };
    let pixels = crate::rows(w as u32, h as u32, &pixel);
    let fill = |image: &mut Image, which: fn(&([f32; 4], [f32; 4], [f32; 4], f32)) -> [f32; 4]| {
        for (p, q) in image.pixels.iter_mut().zip(&pixels) {
            *p = which(q);
        }
    };
    fill(&mut out.beauty, |q| q.0);
    fill(&mut out.albedo, |q| q.1);
    fill(&mut out.normal, |q| q.2);
    out.variance = pixels.iter().map(|q| q.3).collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Rng;

    /// A frame of a dark and a bright half whose edge is at `edge`, with noise; `variance`
    /// is what the noise is.
    fn frame(edge: u32, rng: &mut Rng, motion: [f32; 2]) -> TemporalFrame {
        let (w, h) = (32u32, 16u32);
        let count = (w * h) as usize;
        let mut beauty = Image::new(w, h);
        let mut albedo = Image::new(w, h);
        for i in 0..count {
            let bright = i as u32 % w >= edge;
            let v = if bright { 0.8 } else { 0.2 } + rng.range(-0.06, 0.06);
            beauty.pixels[i] = [v, v, v, 1.0];
            let a = if bright { 0.7 } else { 0.3 };
            albedo.pixels[i] = [a, a, a, 1.0];
        }
        TemporalFrame::new(Frame {
            width: w,
            height: h,
            beauty,
            albedo,
            normal: Image::new(w, h),
            depth: vec![5.0; count],
            motion: vec![motion; count],
            object_id: vec![0; count],
            material_id: vec![0; count],
            // Uniform noise of half-width 0.06.
            variance: vec![0.06 * 0.06 / 3.0; count],
        })
    }

    fn spread(frame: &Frame, column: u32) -> f32 {
        let (w, h) = (frame.width, frame.height);
        let values: Vec<f32> = (0..h)
            .map(|y| frame.beauty.pixels[(y * w + column) as usize][0])
            .collect();
        let mean = values.iter().sum::<f32>() / h as f32;
        values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / h as f32
    }

    #[test]
    fn a_still_picture_gains_the_samples_of_the_frames_around_it() {
        let mut rng = Rng::new(5);
        let frames: Vec<TemporalFrame> = (0..5).map(|_| frame(16, &mut rng, [0.0, 0.0])).collect();
        let others: Vec<(i32, &TemporalFrame)> = [(-2, 0), (-1, 1), (1, 3), (2, 4)]
            .into_iter()
            .map(|(offset, i)| (offset, &frames[i]))
            .collect();
        let out = accumulate(&frames[2], &others, 2, 1.0);
        let before = spread(&frames[2].frame(), 4);
        assert!(spread(&out, 4) < before * 0.3, "{} against {before}", spread(&out, 4));
        // And it says so, so the denoiser smooths less.
        assert!(out.variance[100] < frames[2].frame().variance[100] * 0.3);
        // The edge is still an edge.
        assert!(out.beauty.pixels[15][0] < 0.3 && out.beauty.pixels[16][0] > 0.7);
        // Alone, a frame is returned as it is.
        assert_eq!(accumulate(&frames[2], &[], 2, 1.0), frames[2].frame());
    }

    #[test]
    fn what_moves_is_followed_and_does_not_trail() {
        let mut rng = Rng::new(6);
        // The edge moves 3 pixels a frame to the right, and the motion image says so.
        let frames: Vec<TemporalFrame> = (0..3).map(|k| frame(10 + 3 * k, &mut rng, [3.0, 0.0])).collect();
        let others = [(-1, &frames[0]), (1, &frames[2])];
        let out = accumulate(&frames[1], &others, 2, 1.0);
        assert!(out.beauty.pixels[12][0] < 0.3 && out.beauty.pixels[13][0] > 0.7);
        assert!(spread(&out, 4) < spread(&frames[1].frame(), 4) * 0.6);
        // The same pictures with a motion image that says nothing moved: the frames around
        // disagree near the edge and are left out there, so nothing trails.
        let mut still = frames[1].clone();
        still.motion.fill([0.0, 0.0]);
        let out = accumulate(&still, &others, 2, 1.0);
        for x in [10usize, 11, 12, 13, 14, 15] {
            let (got, was) = (out.beauty.pixels[x][0], frames[1].frame().beauty.pixels[x][0]);
            assert!((got - was).abs() < 0.08, "column {x}: {got} from {was}");
        }
    }
}
