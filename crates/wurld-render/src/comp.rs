//! Compositing and grading: everything between the renderer's linear frame
//! and the picture. All settings are plain data (serde), so a pipeline can
//! keep a [`Grade`] per shot.
//!
//! [`Grade::apply`] turns scene-linear radiance into display-linear values in
//! 0..1; `Image::to_srgb8` and the PNG writer encode those for the screen.

use crate::sampler::combine;
use serde::{Deserialize, Serialize};
use wurld_core::hash::unit_f32;
use wurld_core::math::{ln, pow};
use wurld_core::{Image, Vec3};

/// How scene brightness is squeezed into what a screen can show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToneMap {
    /// AgX (Troy Sobotka), by the polynomial fit of Benjamin Wrensch: bright
    /// colours fade towards white without turning garish.
    #[default]
    Agx,
    /// AgX with its "punchy" look: more contrast and colour, and darker shadows.
    AgxPunchy,
    /// The ACES filmic curve, by the fit of Krzysztof Narkowicz: punchier.
    Aces,
    /// Clip at 1.
    Clip,
}

fn rgb(p: [f32; 4]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

pub(crate) fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

fn agx(c: Vec3, punchy: bool) -> Vec3 {
    const MIN_EV: f32 = -12.473_93;
    const MAX_EV: f32 = 4.026_069;
    let c = c.max(Vec3::ZERO);
    let v = Vec3::new(
        0.842_479 * c.x + 0.078_433_6 * c.y + 0.079_223_7 * c.z,
        0.042_328_2 * c.x + 0.878_468_6 * c.y + 0.079_166_1 * c.z,
        0.042_375_6 * c.x + 0.078_433_6 * c.y + 0.879_143 * c.z,
    );
    let curve = |x: f32| {
        let x = ((ln(x.max(1e-10)) / std::f32::consts::LN_2).clamp(MIN_EV, MAX_EV) - MIN_EV) / (MAX_EV - MIN_EV);
        let (x2, x4) = (x * x, x * x * x * x);
        15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232
    };
    let mut v = Vec3::new(curve(v.x), curve(v.y), curve(v.z));
    if punchy {
        v = Vec3::new(
            pow(v.x.max(0.0), 1.35),
            pow(v.y.max(0.0), 1.35),
            pow(v.z.max(0.0), 1.35),
        );
        let l = luminance(v);
        v = Vec3::splat(l) + (v - l) * 1.4;
    }
    let v = Vec3::new(
        1.196_879 * v.x - 0.098_020_9 * v.y - 0.099_029_7 * v.z,
        -0.052_896_9 * v.x + 1.151_903_1 * v.y - 0.098_961_2 * v.z,
        -0.052_971_6 * v.x - 0.098_043_4 * v.y + 1.151_073_7 * v.z,
    )
    .clamp(Vec3::ZERO, Vec3::ONE);
    // The curve's output is display-encoded with a 2.2 power.
    Vec3::new(pow(v.x, 2.2), pow(v.y, 2.2), pow(v.z, 2.2))
}

fn aces(c: Vec3) -> Vec3 {
    let c = c.max(Vec3::ZERO) * 0.6;
    ((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14)).clamp(Vec3::ZERO, Vec3::ONE)
}

/// Scene values are scaled by this before tone mapping, which exposes for
/// daylight: on the renderer's scale (a white card facing the full sun has
/// radiance 1) sunlit ground then sits in the upper middle of the range.
pub const KEY: f32 = 1.6;

/// Photographic metering: the stops of exposure that make a scene-linear picture sit well
/// in the tone map's range, as a camera's meter would choose them. Add the result to the
/// stops given to [`Grade::apply`].
///
/// The meter reads the picture as a matrix meter does: the average of the logarithm of
/// brightness, weighted towards the centre, is put at middle grey, and then the exposure is
/// held back as far as needed to keep the bright end (a sunlit sky, a white wall) from
/// washing out. Dark scenes are only partly brightened, so dusk stays dusk and night night.
pub fn meter(image: &Image) -> f32 {
    let (width, height) = (image.width as usize, image.height as usize);
    if width == 0 || height == 0 {
        return 0.0;
    }
    // About 20 000 samples on a grid are plenty and make the cost independent of size.
    let step = (((width * height) as f32 / 20_000.0).sqrt().floor() as usize).max(1);
    let mut values: Vec<f32> = Vec::new();
    for y in (step / 2..height).step_by(step) {
        for x in (step / 2..width).step_by(step) {
            let l = luminance(rgb(image.pixels[y * width + x]));
            if !l.is_finite() {
                continue;
            }
            values.push(l.max(1e-6));
        }
    }
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f32::total_cmp);
    let at = |fraction: f32| values[((values.len() - 1) as f32 * fraction) as usize];
    let (bright, upper) = (at(0.97), at(0.8));
    // Deep shadow must not drag the average down, or a room with a dark floor and ceiling
    // is exposed for them and its walls wash out: nothing counts as darker than six stops
    // under the highlights.
    let floor = bright / 64.0;
    let (mut sum, mut total) = (0.0f64, 0.0f64);
    for y in (step / 2..height).step_by(step) {
        for x in (step / 2..width).step_by(step) {
            let l = luminance(rgb(image.pixels[y * width + x]));
            if !l.is_finite() {
                continue;
            }
            let (dx, dy) = (
                (x as f32 + 0.5) / width as f32 - 0.5,
                (y as f32 + 0.5) / height as f32 - 0.5,
            );
            let weight = 1.0 / (1.0 + 6.0 * (dx * dx + dy * dy));
            sum += (ln(l.max(floor).max(1e-6)) * weight) as f64;
            total += weight as f64;
        }
    }
    let average = wurld_core::math::exp((sum / total) as f32);
    // Middle grey for the average, held back so that the brightest few percent stay under
    // 2.8 stops over it and the upper fifth under 1.8, where surfaces still have colour and shape.
    let mut gain = (METER_GREY / average)
        .min(METER_GREY * 7.0 / bright)
        .min(METER_GREY * 3.5 / upper.max(1e-6));
    // Scenes dimmer than a sunny day are followed only half of the way down, so an
    // overcast day is a little darker, dusk is dusk and night is night.
    let daylight = METER_GREY / 0.042;
    if gain > daylight {
        gain = daylight * pow(gain / daylight, 0.5);
    }
    (ln(gain.clamp(0.05, 4096.0) / KEY) / std::f32::consts::LN_2).clamp(-6.0, 12.0)
}

/// The scene brightness that [`meter`] puts in the middle of the range.
const METER_GREY: f32 = 0.17;

impl ToneMap {
    pub fn apply(self, c: Vec3) -> Vec3 {
        let c = c * KEY;
        match self {
            ToneMap::Agx => agx(c, false),
            ToneMap::AgxPunchy => agx(c, true),
            ToneMap::Aces => aces(c),
            ToneMap::Clip => c.clamp(Vec3::ZERO, Vec3::ONE),
        }
    }
}

/// A look for a shot. The defaults change nothing but the tone map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Grade {
    /// Stops of exposure, added to the scene's own (and to the metered exposure, as
    /// exposure compensation, when `auto_exposure` is on).
    pub exposure: f32,
    /// Meter the picture like a camera ([`meter`]) instead of trusting the fixed [`KEY`].
    /// Stills meter themselves; a film meters each shot once and holds it.
    pub auto_exposure: bool,
    /// White balance: -1 is cool (blue), 1 is warm (amber).
    pub temperature: f32,
    /// White balance: -1 is green, 1 is magenta.
    pub tint: f32,
    /// 1 is neutral; applied around mid grey after tone mapping.
    pub contrast: f32,
    /// 1 is neutral, 0 is black and white.
    pub saturation: f32,
    pub tone_map: ToneMap,
    /// Strength of the glow around bright areas. 0 is off.
    pub bloom: f32,
    /// Scene brightness above which things glow.
    pub bloom_threshold: f32,
    /// Glow radius as a fraction of the image height.
    pub bloom_radius: f32,
    /// Darkening towards the corners, 0 to 1.
    pub vignette: f32,
    /// Film grain, 0 to about 0.1.
    pub grain: f32,
    /// Lens distortion: positive bulges (barrel), negative pinches (pincushion).
    pub distortion: f32,
    /// Colour fringing towards the edges, in pixels at the corner of a 1080p frame.
    pub fringe: f32,
    /// A `.cube` file applied last, relative to the file that holds this grade.
    pub lut: Option<String>,
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            auto_exposure: false,
            temperature: 0.0,
            tint: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            tone_map: ToneMap::default(),
            bloom: 0.0,
            bloom_threshold: 1.5,
            bloom_radius: 0.02,
            vignette: 0.0,
            grain: 0.0,
            distortion: 0.0,
            fringe: 0.0,
            lut: None,
        }
    }
}

impl Grade {
    /// The house look for stills. AgX alone is a flat negative; this prints it with the
    /// contrast and colour of a photograph, and meters the exposure like a camera.
    pub fn still() -> Self {
        Self {
            contrast: 1.12,
            saturation: 1.06,
            auto_exposure: true,
            ..Default::default()
        }
    }

    /// The house look for films: the still look with a little glow, vignette and grain.
    pub fn film() -> Self {
        Self {
            contrast: 1.12,
            saturation: 1.06,
            auto_exposure: true,
            bloom: 0.12,
            vignette: 0.22,
            grain: 0.018,
            ..Default::default()
        }
    }

    /// The stops to pass to [`Grade::apply`] for a picture: the scene's own exposure, plus
    /// what the meter reads from `image` when this grade asks for auto exposure.
    pub fn stops(&self, image: &Image, scene_stops: f32) -> f32 {
        scene_stops + if self.auto_exposure { meter(image) } else { 0.0 }
    }

    /// Grades a scene-linear image to display-linear 0..1. `stops` is the
    /// scene's own exposure, `lut` the loaded [`Grade::lut`], and `frame`
    /// varies the grain.
    pub fn apply(&self, image: &Image, stops: f32, lut: Option<&Lut>, frame: u32) -> Image {
        let (width, height) = (image.width as usize, image.height as usize);
        let mut work = image.clone();
        if self.distortion != 0.0 || self.fringe != 0.0 {
            work = distort(&work, self.distortion, self.fringe);
        }
        if self.bloom > 0.0 {
            bloom(&mut work, self.bloom, self.bloom_threshold, self.bloom_radius);
        }
        let gain = pow(2.0, self.exposure + stops);
        // White balance as gains that leave luminance about where it was.
        let balance = Vec3::new(
            1.0 + 0.25 * self.temperature + 0.1 * self.tint,
            1.0 - 0.15 * self.tint,
            1.0 - 0.25 * self.temperature + 0.1 * self.tint,
        );
        let balance = balance / luminance(balance) * gain;
        let (cx, cy) = (width as f32 * 0.5, height as f32 * 0.5);
        let corner = (cx * cx + cy * cy).sqrt();
        for y in 0..height {
            for x in 0..width {
                let p = &mut work.pixels[y * width + x];
                let mut c = self.tone_map.apply(rgb(*p) * balance);
                if self.contrast != 1.0 {
                    // A power curve pivoting on mid grey keeps black and white in place.
                    let pivot = 0.18;
                    c = Vec3::new(
                        pivot * pow(c.x / pivot, self.contrast),
                        pivot * pow(c.y / pivot, self.contrast),
                        pivot * pow(c.z / pivot, self.contrast),
                    )
                    .min(Vec3::ONE);
                }
                if self.saturation != 1.0 {
                    let l = luminance(c);
                    c = (Vec3::splat(l) + (c - l) * self.saturation).clamp(Vec3::ZERO, Vec3::ONE);
                }
                if let Some(lut) = lut {
                    c = lut.apply(c);
                }
                if self.vignette > 0.0 {
                    let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                    let r2 = (dx * dx + dy * dy) / (corner * corner);
                    let falloff = 1.0 / (1.0 + r2 * self.vignette * 2.0);
                    c *= falloff * falloff;
                }
                if self.grain > 0.0 {
                    let key = combine(combine(x as u32, y as u32), frame);
                    // Two hashes summed: a soft bell rather than flat noise.
                    let n = unit_f32(key) + unit_f32(combine(key, 1)) - 1.0;
                    let l = luminance(c);
                    c = (c + Vec3::splat(n * self.grain * (0.35 + 1.3 * l * (1.0 - l)))).clamp(Vec3::ZERO, Vec3::ONE);
                }
                *p = [c.x, c.y, c.z, p[3]];
            }
        }
        work
    }
}

fn bilinear(image: &Image, x: f32, y: f32) -> Vec3 {
    let (w, h) = (image.width as i32, image.height as i32);
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let at = |x: i32, y: i32| rgb(image.pixels[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize]);
    let (x0, y0) = (x0 as i32, y0 as i32);
    at(x0, y0)
        .lerp(at(x0 + 1, y0), tx)
        .lerp(at(x0, y0 + 1).lerp(at(x0 + 1, y0 + 1), tx), ty)
}

fn distort(image: &Image, amount: f32, fringe: f32) -> Image {
    let (w, h) = (image.width as f32, image.height as f32);
    let (cx, cy) = (w * 0.5, h * 0.5);
    let corner2 = cx * cx + cy * cy;
    // Scale so the frame stays filled: the corner (barrel) or the edge (pincushion) maps to itself.
    let fit = if amount >= 0.0 {
        1.0 + amount
    } else {
        1.0 + amount * (cy * cy / corner2)
    };
    let spread = fringe * (h / 1080.0) / corner2.sqrt();
    let mut out = image.clone();
    for y in 0..image.height {
        for x in 0..image.width {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let r2 = (dx * dx + dy * dy) / corner2;
            let k = (1.0 + amount * r2) / fit;
            let sample = |shift: f32| {
                let k = k * (1.0 + shift * spread * r2.sqrt());
                bilinear(image, cx + dx * k, cy + dy * k)
            };
            let c = if fringe != 0.0 {
                Vec3::new(sample(1.0).x, sample(0.0).y, sample(-1.0).z)
            } else {
                sample(0.0)
            };
            let i = (y * image.width + x) as usize;
            out.pixels[i] = [c.x, c.y, c.z, image.pixels[i][3]];
        }
    }
    out
}

/// A separable Gaussian blur of `sigma` pixels.
pub(crate) fn blur(pixels: &mut [Vec3], width: usize, height: usize, sigma: f32) {
    if sigma <= 0.05 {
        return;
    }
    let radius = (sigma * 2.5).ceil() as i32;
    let kernel: Vec<f32> = (-radius..=radius)
        .map(|i| wurld_core::math::exp(-(i * i) as f32 / (2.0 * sigma * sigma)))
        .collect();
    let total: f32 = kernel.iter().sum();
    let mut temp = vec![Vec3::ZERO; pixels.len()];
    for y in 0..height {
        for x in 0..width {
            let mut sum = Vec3::ZERO;
            for (k, weight) in kernel.iter().enumerate() {
                let sx = (x as i32 + k as i32 - radius).clamp(0, width as i32 - 1) as usize;
                sum += pixels[y * width + sx] * *weight;
            }
            temp[y * width + x] = sum / total;
        }
    }
    for y in 0..height {
        for x in 0..width {
            let mut sum = Vec3::ZERO;
            for (k, weight) in kernel.iter().enumerate() {
                let sy = (y as i32 + k as i32 - radius).clamp(0, height as i32 - 1) as usize;
                sum += temp[sy * width + x] * *weight;
            }
            pixels[y * width + x] = sum / total;
        }
    }
}

fn bloom(image: &mut Image, strength: f32, threshold: f32, radius: f32) {
    let (width, height) = (image.width as usize, image.height as usize);
    // Work at reduced size: the glow is soft anyway.
    let sigma = (radius * height as f32).max(1.0);
    let step = ((sigma / 3.0).floor() as usize).clamp(1, 16);
    let (sw, sh) = (width.div_ceil(step), height.div_ceil(step));
    let mut small = vec![Vec3::ZERO; sw * sh];
    let mut counts = vec![0.0f32; sw * sh];
    for y in 0..height {
        for x in 0..width {
            let c = rgb(image.pixels[y * width + x]);
            let l = luminance(c);
            // Keep what is above the threshold, and tame single hot pixels.
            let bright = if l > threshold {
                c * ((l - threshold) / l)
            } else {
                Vec3::ZERO
            };
            let bright = bright * (1.0 / (1.0 + luminance(bright) * 0.02));
            small[(y / step) * sw + x / step] += bright;
            counts[(y / step) * sw + x / step] += 1.0;
        }
    }
    for (value, count) in small.iter_mut().zip(&counts) {
        *value /= count.max(1.0);
    }
    let mut wide = small.clone();
    blur(&mut small, sw, sh, sigma / step as f32);
    blur(&mut wide, sw, sh, sigma * 4.0 / step as f32);
    let glow = Image {
        width: sw as u32,
        height: sh as u32,
        pixels: small
            .iter()
            .zip(&wide)
            .map(|(a, b)| {
                let c = *a * 0.65 + *b * 0.35;
                [c.x, c.y, c.z, 1.0]
            })
            .collect(),
    };
    for y in 0..height {
        for x in 0..width {
            let g = bilinear(&glow, (x as f32 + 0.5) / step as f32, (y as f32 + 0.5) / step as f32);
            let p = &mut image.pixels[y * width + x];
            p[0] += g.x * strength;
            p[1] += g.y * strength;
            p[2] += g.z * strength;
        }
    }
}

/// A 3D lookup table from a `.cube` file.
#[derive(Clone, Debug, PartialEq)]
pub struct Lut {
    size: usize,
    min: Vec3,
    max: Vec3,
    /// Red changes fastest, then green, then blue.
    table: Vec<Vec3>,
}

fn srgb_encode(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * pow(v, 1.0 / 2.4) - 0.055
    }
}

fn srgb_decode(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        pow((v + 0.055) / 1.055, 2.4)
    }
}

impl Lut {
    /// Parses the text of a `.cube` file (3D tables only).
    pub fn parse(text: &str) -> Result<Self, String> {
        let (mut size, mut min, mut max) = (0usize, Vec3::ZERO, Vec3::ONE);
        let mut table = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut words = line.split_whitespace();
            let first = words.next().expect("the line is not empty");
            let three = |words: &mut dyn Iterator<Item = &str>| -> Result<Vec3, String> {
                let mut v = [0.0f32; 3];
                for slot in &mut v {
                    *slot = words
                        .next()
                        .and_then(|w| w.parse().ok())
                        .ok_or_else(|| format!("line {}: expected three numbers", number + 1))?;
                }
                Ok(Vec3::from(v))
            };
            match first {
                "TITLE" => {}
                "LUT_3D_SIZE" => {
                    size = words.next().and_then(|w| w.parse().ok()).ok_or("bad LUT_3D_SIZE")?;
                }
                "LUT_1D_SIZE" => return Err("1D tables are not supported".into()),
                "DOMAIN_MIN" => min = three(&mut words)?,
                "DOMAIN_MAX" => max = three(&mut words)?,
                _ if first.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') => {
                    table.push(three(&mut line.split_whitespace())?);
                }
                _ => {}
            }
        }
        if size < 2 || table.len() != size * size * size {
            return Err(format!(
                "expected {} entries for size {size}, found {}",
                size * size * size,
                table.len()
            ));
        }
        Ok(Self { size, min, max, table })
    }

    /// The table with no effect, for tests and as a starting point.
    pub fn identity(size: usize) -> Self {
        let n = size.max(2);
        let mut table = Vec::with_capacity(n * n * n);
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    table.push(Vec3::new(r as f32, g as f32, b as f32) / (n - 1) as f32);
                }
            }
        }
        Self {
            size: n,
            min: Vec3::ZERO,
            max: Vec3::ONE,
            table,
        }
    }

    /// The text of a `.cube` file for this table.
    pub fn to_cube(&self) -> String {
        let mut out = format!("LUT_3D_SIZE {}\n", self.size);
        for v in &self.table {
            out.push_str(&format!("{} {} {}\n", v.x, v.y, v.z));
        }
        out
    }

    /// Looks up a display-linear colour. Tables index and return display-encoded (sRGB) values.
    pub fn apply(&self, c: Vec3) -> Vec3 {
        let encoded = Vec3::new(srgb_encode(c.x), srgb_encode(c.y), srgb_encode(c.z));
        let n = self.size;
        let q = ((encoded - self.min) / (self.max - self.min)).clamp(Vec3::ZERO, Vec3::ONE) * (n - 1) as f32;
        let base = q.floor().min(Vec3::splat((n - 2) as f32));
        let f = q - base;
        let (r, g, b) = (base.x as usize, base.y as usize, base.z as usize);
        let at = |r: usize, g: usize, b: usize| self.table[(b * n + g) * n + r];
        let row = |g: usize, b: usize| at(r, g, b).lerp(at(r + 1, g, b), f.x);
        let v = row(g, b)
            .lerp(row(g + 1, b), f.y)
            .lerp(row(g, b + 1).lerp(row(g + 1, b + 1), f.y), f.z);
        Vec3::new(srgb_decode(v.x), srgb_decode(v.y), srgb_decode(v.z)).clamp(Vec3::ZERO, Vec3::ONE)
    }
}

/// Lays `layer` over `base` by the layer's alpha times `opacity`. Both are display-linear.
pub fn over(base: &mut Image, layer: &Image, opacity: f32) {
    assert_eq!(
        (base.width, base.height),
        (layer.width, layer.height),
        "layers must match in size"
    );
    for (b, l) in base.pixels.iter_mut().zip(&layer.pixels) {
        let a = (l[3] * opacity).clamp(0.0, 1.0);
        for k in 0..3 {
            b[k] = b[k] * (1.0 - a) + l[k] * a;
        }
        b[3] = a + b[3] * (1.0 - a);
    }
}

/// Joins two images of the same size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Merge {
    /// `a + b`.
    Add,
    /// `a * b`.
    Multiply,
    /// `1 - (1 - a)(1 - b)`: brightens without clipping.
    Screen,
    /// The brighter of the two.
    Lighten,
}

pub fn merge(base: &mut Image, layer: &Image, mode: Merge, opacity: f32) {
    assert_eq!(
        (base.width, base.height),
        (layer.width, layer.height),
        "layers must match in size"
    );
    for (b, l) in base.pixels.iter_mut().zip(&layer.pixels) {
        for k in 0..3 {
            let v = match mode {
                Merge::Add => b[k] + l[k],
                Merge::Multiply => b[k] * l[k],
                Merge::Screen => 1.0 - (1.0 - b[k]) * (1.0 - l[k]),
                Merge::Lighten => b[k].max(l[k]),
            };
            b[k] += (v - b[k]) * opacity;
        }
    }
}

/// A cross-dissolve: `a` at `t = 0`, `b` at `t = 1`.
pub fn dissolve(a: &Image, b: &Image, t: f32) -> Image {
    assert_eq!((a.width, a.height), (b.width, b.height), "frames must match in size");
    let t = t.clamp(0.0, 1.0);
    Image {
        width: a.width,
        height: a.height,
        pixels: a
            .pixels
            .iter()
            .zip(&b.pixels)
            .map(|(p, q)| std::array::from_fn(|k| p[k] + (q[k] - p[k]) * t))
            .collect(),
    }
}

/// Fades an image towards a colour: untouched at `t = 0`, the colour at `t = 1`.
pub fn fade(image: &mut Image, colour: Vec3, t: f32) {
    let t = t.clamp(0.0, 1.0);
    for p in &mut image.pixels {
        for k in 0..3 {
            p[k] += (colour[k] - p[k]) * t;
        }
    }
}

/// Scales an image down by averaging (or up by repeating). Used for thumbnails and contact sheets.
pub fn resize(image: &Image, width: u32, height: u32) -> Image {
    let mut out = Image::new(width, height);
    let (sx, sy) = (image.width as f32 / width as f32, image.height as f32 / height as f32);
    for y in 0..height {
        for x in 0..width {
            let (x0, x1) = (
                (x as f32 * sx) as u32,
                (((x + 1) as f32 * sx).ceil() as u32).min(image.width),
            );
            let (y0, y1) = (
                (y as f32 * sy) as u32,
                (((y + 1) as f32 * sy).ceil() as u32).min(image.height),
            );
            let mut sum = [0.0f32; 4];
            let mut count = 0.0;
            for yy in y0..y1.max(y0 + 1) {
                for xx in x0..x1.max(x0 + 1) {
                    let p = image.get(xx.min(image.width - 1), yy.min(image.height - 1));
                    for k in 0..4 {
                        sum[k] += p[k];
                    }
                    count += 1.0;
                }
            }
            out.set(x, y, sum.map(|v| v / count));
        }
    }
    out
}

/// Copies `tile` into `sheet` with its top left corner at `(x, y)`, clipped to the sheet.
pub fn paste(sheet: &mut Image, tile: &Image, x: u32, y: u32) {
    for ty in 0..tile.height.min(sheet.height.saturating_sub(y)) {
        for tx in 0..tile.width.min(sheet.width.saturating_sub(x)) {
            sheet.set(x + tx, y + ty, tile.get(tx, ty));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_meter_exposes_for_what_is_lit_and_keeps_dusk_dim() {
        let picture = |f: &dyn Fn(u32, u32) -> f32| Image {
            width: 64,
            height: 36,
            pixels: (0..64 * 36)
                .map(|i| [f(i % 64, i / 64); 3])
                .map(|[r, g, b]| [r, g, b, 1.0])
                .collect(),
        };
        let shown = |image: &Image, value: f32| value * pow(2.0, meter(image)) * KEY;
        // A sunny day: mid-tones land near middle grey.
        let day = picture(&|x, _| if x % 3 == 0 { 0.2 } else { 0.04 });
        assert!((shown(&day, 0.06) - 0.17).abs() < 0.08, "{}", shown(&day, 0.06));
        // A lamp-lit room: pale walls, and a floor and ceiling in near darkness. The walls
        // must keep their shape, however much darkness there is around them.
        let room = picture(&|_, y| if (12..24).contains(&y) { 0.02 } else { 0.00002 });
        let walls = shown(&room, 0.02);
        assert!(walls > 0.1 && walls < 0.65, "{walls}");
        // Dusk is a thirtieth as bright as day and is shown darker than day, not the same.
        let dusk = picture(&|x, _| if x % 3 == 0 { 0.2 / 30.0 } else { 0.04 / 30.0 });
        let ratio = shown(&dusk, 0.06 / 30.0) / shown(&day, 0.06);
        assert!(ratio < 0.6 && ratio > 0.1, "{ratio}");
    }

    fn flat(width: u32, height: u32, c: [f32; 3]) -> Image {
        Image {
            width,
            height,
            pixels: vec![[c[0], c[1], c[2], 1.0]; (width * height) as usize],
        }
    }

    #[test]
    fn tone_maps_are_monotonic_and_bounded() {
        for map in [ToneMap::Agx, ToneMap::AgxPunchy, ToneMap::Aces, ToneMap::Clip] {
            let mut last = -1.0;
            for i in 0..200 {
                let x = pow(2.0, i as f32 * 0.1 - 12.0);
                let y = map.apply(Vec3::splat(x)).y;
                assert!((0.0..=1.0).contains(&y), "{map:?} gave {y} for {x}");
                assert!(y >= last - 1e-4, "{map:?} dips at {x}");
                last = y;
            }
            assert!(map.apply(Vec3::ZERO).max_element() < 0.01);
            assert!(map.apply(Vec3::splat(1000.0)).min_element() > 0.95, "{map:?}");
            // Mid grey lands in the middle of the display range.
            let grey = srgb_encode(map.apply(Vec3::splat(0.18 / KEY)).y);
            assert!((0.3..0.56).contains(&grey), "{map:?}: {grey}");
        }
        // A saturated bright red drifts towards white under AgX rather than clipping to pure red.
        let red = ToneMap::Agx.apply(Vec3::new(20.0, 0.5, 0.5));
        assert!(red.y > 0.3 && red.x > red.y);
    }

    #[test]
    fn default_grade_only_tone_maps_and_settings_do_what_they_say() {
        let image = flat(8, 8, [0.18, 0.18, 0.18]);
        let base = Grade::default().apply(&image, 0.0, None, 0);
        assert_eq!(rgb(base.get(3, 3)), ToneMap::Agx.apply(Vec3::splat(0.18)));
        let level = |g: Grade| luminance(rgb(g.apply(&image, 0.0, None, 0).get(4, 4)));
        let mid = level(Grade::default());
        assert!(
            level(Grade {
                exposure: 1.0,
                ..Default::default()
            }) > mid * 1.3
        );
        assert!(
            (level(Grade::default()) - luminance(rgb(Grade::default().apply(&image, 1.0, None, 0).get(0, 0)))).abs()
                > 0.05
        );
        let warm = rgb(Grade {
            temperature: 0.8,
            ..Default::default()
        }
        .apply(&image, 0.0, None, 0)
        .get(0, 0));
        assert!(warm.x > warm.z * 1.2);
        let grey = rgb(Grade {
            saturation: 0.0,
            temperature: 0.8,
            ..Default::default()
        }
        .apply(&image, 0.0, None, 0)
        .get(0, 0));
        assert!((grey.x - grey.z).abs() < 1e-5);
        let vignetted = Grade {
            vignette: 0.8,
            ..Default::default()
        }
        .apply(&image, 0.0, None, 0);
        assert!(vignetted.get(0, 0)[1] < vignetted.get(4, 4)[1] * 0.8);
        let grainy = Grade {
            grain: 0.05,
            ..Default::default()
        };
        let (a, b) = (grainy.apply(&image, 0.0, None, 1), grainy.apply(&image, 0.0, None, 2));
        assert_ne!(a, b, "grain changes from frame to frame");
        assert_eq!(a, grainy.apply(&image, 0.0, None, 1), "and repeats for the same frame");
        let json = serde_json::to_string(&Grade::film()).unwrap();
        assert_eq!(serde_json::from_str::<Grade>(&json).unwrap(), Grade::film());
        assert_eq!(
            serde_json::from_str::<Grade>(r#"{ "exposure": 0.5, "tone_map": "aces" }"#)
                .unwrap()
                .tone_map,
            ToneMap::Aces
        );
        assert!(serde_json::from_str::<Grade>(r#"{ "exposre": 0.5 }"#).is_err());
    }

    #[test]
    fn bloom_spreads_light_and_distortion_keeps_the_centre() {
        let mut image = flat(64, 64, [0.05, 0.05, 0.05]);
        image.set(32, 32, [400.0, 400.0, 400.0, 1.0]);
        let glow = Grade {
            bloom: 0.5,
            tone_map: ToneMap::Clip,
            ..Default::default()
        }
        .apply(&image, 0.0, None, 0);
        assert!(glow.get(36, 32)[0] > 0.06, "light spills to neighbours");
        assert!(glow.get(2, 2)[0] < glow.get(36, 32)[0]);
        let mut ramp = flat(64, 64, [0.0; 3]);
        for y in 0..64 {
            for x in 0..64 {
                ramp.set(x, y, [x as f32 / 63.0, y as f32 / 63.0, 0.0, 1.0]);
            }
        }
        let bent = distort(&ramp, 0.2, 0.0);
        assert!((bent.get(32, 32)[0] - ramp.get(32, 32)[0]).abs() < 0.02);
        assert!(
            bent.get(8, 32)[0] > ramp.get(8, 32)[0],
            "barrel distortion pulls the edges in"
        );
    }

    #[test]
    fn luts_parse_and_apply() {
        let identity = Lut::identity(5);
        let c = Vec3::new(0.2, 0.5, 0.8);
        assert!((identity.apply(c) - c).length() < 2e-3);
        let parsed = Lut::parse(&identity.to_cube()).unwrap();
        assert_eq!(parsed, identity);
        // A table that swaps red and blue.
        let mut text = String::from("# swap\nTITLE \"swap\"\nLUT_3D_SIZE 2\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n");
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    text.push_str(&format!("{b} {g} {r}\n"));
                }
            }
        }
        let swapped = Lut::parse(&text).unwrap().apply(c);
        assert!((swapped - Vec3::new(0.8, 0.5, 0.2)).length() < 2e-3);
        assert!(Lut::parse("LUT_3D_SIZE 2\n0 0 0\n").is_err());
        let graded = Grade::default().apply(&flat(2, 2, [0.5, 0.1, 0.1]), 0.0, Some(&Lut::parse(&text).unwrap()), 0);
        assert!(graded.get(0, 0)[2] > graded.get(0, 0)[0]);
    }

    #[test]
    fn layers_dissolves_and_fades() {
        let mut base = flat(4, 4, [0.0, 0.0, 0.0]);
        let mut layer = flat(4, 4, [1.0, 0.5, 0.0]);
        layer.pixels[0][3] = 0.25;
        over(&mut base, &layer, 1.0);
        assert_eq!(base.get(0, 0)[0], 0.25);
        assert_eq!(base.get(1, 0)[0], 1.0);
        let (a, b) = (flat(2, 2, [0.0; 3]), flat(2, 2, [1.0; 3]));
        assert_eq!(dissolve(&a, &b, 0.25).get(0, 0)[0], 0.25);
        let mut faded = b.clone();
        fade(&mut faded, Vec3::ZERO, 0.75);
        assert_eq!(faded.get(1, 1)[1], 0.25);
        let mut lit = flat(2, 2, [0.5; 3]);
        merge(&mut lit, &flat(2, 2, [0.5; 3]), Merge::Screen, 1.0);
        assert_eq!(lit.get(0, 0)[0], 0.75);
        let small = resize(&flat(8, 4, [0.3; 3]), 4, 2);
        assert_eq!((small.width, small.height, small.get(3, 1)[0]), (4, 2, 0.3));
        let mut sheet = flat(8, 8, [0.0; 3]);
        paste(&mut sheet, &small, 6, 7);
        assert_eq!((sheet.get(7, 7)[0], sheet.get(5, 7)[0]), (0.3, 0.0));
    }
}
