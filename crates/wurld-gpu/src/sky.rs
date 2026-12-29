//! The sky dome on the CPU: a single-scattering atmosphere (after Nishita)
//! baked to a small table. The renderer uploads the table as a texture, and
//! projects it to spherical harmonics to light surfaces.
//!
//! The model and its constants follow `wurld_render::sky`, so the realtime
//! picture and the path tracer agree on the colour of the sky and the sun.
//! The table here is smaller and is stored relative to the sun's bearing,
//! which makes it symmetric (half is computed) and independent of azimuth.

use std::f32::consts::{PI, TAU};
use wurld_core::math::{atan2, cos, exp, pow, sin};
use wurld_core::{Environment, Sky, Vec3};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;

const EARTH: f32 = 6_360_000.0;
const TOP: f32 = 6_420_000.0;
const RAYLEIGH: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
const RAYLEIGH_HEIGHT: f32 = 8000.0;
const MIE_HEIGHT: f32 = 1200.0;
const OZONE: Vec3 = Vec3::new(0.65e-6, 1.88e-6, 0.085e-6);
/// The path tracer's multiple scattering and ground bounce, strongest in blue.
const MULTIPLE_SCATTERING: Vec3 = Vec3::new(2.0, 2.2, 2.5);

fn mie_coefficient(turbidity: f32) -> f32 {
    3.2e-6 * pow((turbidity - 1.0).max(0.05), 1.4)
}

/// Rows crowd towards the horizon. As in the path tracer, use the signed
/// square root of the direction's height so a lookup needs no inverse sine.
fn height_of_row(v: f32) -> f32 {
    let s = 2.0 * v - 1.0;
    s * s.abs()
}

fn row_of_height(y: f32) -> f32 {
    0.5 + 0.5 * y.abs().min(1.0).sqrt().copysign(y)
}

fn to_shell(r: f32, mu: f32, radius: f32) -> f32 {
    let disc = r * r * (mu * mu - 1.0) + radius * radius;
    -r * mu + disc.max(0.0).sqrt()
}

struct Atmosphere {
    mie: f32,
}

impl Atmosphere {
    /// Optical depths (Rayleigh, Mie, ozone) from `p` towards `dir` to the top.
    fn depth(&self, p: Vec3, dir: Vec3, steps: usize) -> Option<Vec3> {
        let r = p.length();
        let mu = p.dot(dir) / r;
        if mu < 0.0 && r * r * (1.0 - mu * mu) < EARTH * EARTH {
            return None;
        }
        let length = to_shell(r, mu, TOP);
        let ds = length / steps as f32;
        let mut sum = Vec3::ZERO;
        for i in 0..steps {
            let h = (p + dir * ((i as f32 + 0.5) * ds)).length() - EARTH;
            sum += Vec3::new(
                exp(-h / RAYLEIGH_HEIGHT),
                exp(-h / MIE_HEIGHT),
                (1.0 - (h - 25_000.0).abs() / 15_000.0).max(0.0),
            ) * ds;
        }
        Some(sum)
    }

    fn transmittance(&self, depth: Vec3) -> Vec3 {
        let tau = RAYLEIGH * depth.x + Vec3::splat(self.mie * 1.1 * depth.y) + OZONE * depth.z;
        Vec3::new(exp(-tau.x), exp(-tau.y), exp(-tau.z))
    }

    /// Sky radiance towards `dir` for sunlight of irradiance 1 per channel above the air.
    fn scatter(&self, dir: Vec3, sun: Vec3) -> Vec3 {
        const STEPS: usize = 20;
        let origin = Vec3::new(0.0, EARTH + 2.0, 0.0);
        let length = to_shell(origin.y, dir.y, TOP);
        let cos_sun = dir.dot(sun);
        let phase_r = 3.0 / (16.0 * PI) * (1.0 + cos_sun * cos_sun);
        let g = 0.76f32;
        let phase_m = 3.0 / (8.0 * PI) * ((1.0 - g * g) * (1.0 + cos_sun * cos_sun))
            / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * cos_sun, 1.5));
        let (mut sum_r, mut sum_m) = (Vec3::ZERO, Vec3::ZERO);
        let mut view = Vec3::ZERO;
        let mut t0 = 0.0;
        for i in 0..STEPS {
            let f = (i + 1) as f32 / STEPS as f32;
            let t1 = length * f * f;
            let ds = t1 - t0;
            let p = origin + dir * ((t0 + t1) * 0.5);
            t0 = t1;
            let h = (p.length() - EARTH).max(0.0);
            let (dr, dm) = (exp(-h / RAYLEIGH_HEIGHT) * ds, exp(-h / MIE_HEIGHT) * ds);
            let dz = (1.0 - (h - 25_000.0).abs() / 15_000.0).max(0.0) * ds;
            view += Vec3::new(dr, dm, dz) * 0.5;
            if let Some(light) = self.depth(p, sun, 8) {
                let t = self.transmittance(view + light);
                sum_r += t * dr;
                sum_m += t * dm;
            }
            view += Vec3::new(dr, dm, dz) * 0.5;
        }
        sum_r * RAYLEIGH * phase_r + sum_m * self.mie * phase_m
    }
}

/// The sky of an [`Environment`]: radiance by direction, and the sun.
///
/// Light is on the scale where a white surface facing the full sun has radiance 1.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyDome {
    /// `WIDTH` by `HEIGHT` texels, rows from straight down to straight up,
    /// columns by bearing from the sun, anticlockwise seen from above.
    pub table: Vec<Vec3>,
    /// Unit vector towards the sun.
    pub sun_direction: Vec3,
    /// Angle of the sun's bearing in the XZ plane, from +X towards +Z.
    pub sun_bearing: f32,
    /// Radiance of a white surface facing the sun: its colour after the air
    /// has reddened it. Zero when the sun is off or below the horizon.
    pub sun_light: Vec3,
    /// Extinction per metre of the clear air near the ground, for aerial perspective.
    pub haze: Vec3,
}

impl SkyDome {
    pub fn new(environment: &Environment) -> Self {
        let sun = environment.sun;
        let sun_direction = sun.direction();
        let sun_bearing = atan2(sun_direction.z, sun_direction.x);
        // The sun in the table's own frame, where its bearing is zero.
        let flat = (1.0 - sun_direction.y * sun_direction.y).max(0.0).sqrt();
        let local_sun = Vec3::new(flat, sun_direction.y, 0.0);
        let mut sun_light = sun.color * sun.intensity.max(0.0);
        let mut haze = Vec3::ZERO;
        let mut table = vec![Vec3::ZERO; WIDTH * HEIGHT];
        let height = |row: usize| height_of_row((row as f32 + 0.5) / HEIGHT as f32);
        match environment.sky {
            Sky::Physical { turbidity, ground } => {
                let air = Atmosphere {
                    mie: mie_coefficient(turbidity),
                };
                haze = RAYLEIGH + Vec3::splat(air.mie);
                let origin = Vec3::new(0.0, EARTH + 2.0, 0.0);
                // The sun reddens as it sinks; overhead it keeps its own colour.
                let overhead = air.transmittance(air.depth(origin, Vec3::Y, 16).expect("up is clear"));
                let low = Vec3::new(local_sun.x, local_sun.y.max(0.0), 0.0).normalize();
                let towards_sun = air.depth(origin, low, 32).map_or(Vec3::ZERO, |d| air.transmittance(d));
                sun_light *= towards_sun / overhead;
                if sun_direction.y < -0.02 {
                    sun_light = Vec3::ZERO;
                }
                // The sky stays bright when weather dims the direct sun: the air above is still lit.
                let above = sun.color * PI / overhead * MULTIPLE_SCATTERING * environment.sky_intensity;
                for y in HEIGHT / 2..HEIGHT {
                    let up = height(y);
                    let flat = (1.0 - up * up).sqrt();
                    // The dome is symmetric about the sun's bearing.
                    for x in 0..WIDTH / 2 {
                        let azimuth = (x as f32 + 0.5) / WIDTH as f32 * TAU;
                        let dir = Vec3::new(flat * cos(azimuth), up, flat * sin(azimuth));
                        let radiance = air.scatter(dir, local_sun) * above;
                        table[y * WIDTH + x] = radiance;
                        table[y * WIDTH + WIDTH - 1 - x] = radiance;
                    }
                }
                // Below the horizon: ground lit by sun and sky, hazing into the horizon colour.
                let sky_light: Vec3 =
                    (0..WIDTH).map(|x| table[(HEIGHT * 3 / 4) * WIDTH + x]).sum::<Vec3>() / WIDTH as f32;
                let lit = ground * (sun_light * sun_direction.y.max(0.0) + sky_light);
                for y in 0..HEIGHT / 2 {
                    let blend = exp(height(y) * 18.0);
                    for x in 0..WIDTH {
                        let horizon = table[(HEIGHT / 2) * WIDTH + x];
                        table[y * WIDTH + x] = lit.lerp(horizon, blend);
                    }
                }
            }
            Sky::Gradient {
                zenith,
                horizon,
                ground,
            } => {
                for y in 0..HEIGHT {
                    let up = height(y);
                    let colour = if up >= 0.0 {
                        horizon.lerp(zenith, pow(up, 0.6))
                    } else {
                        horizon.lerp(ground, pow(-up, 0.4).min(1.0))
                    };
                    table[y * WIDTH..(y + 1) * WIDTH].fill(colour * environment.sky_intensity);
                }
                if sun_direction.y < -0.02 {
                    sun_light = Vec3::ZERO;
                }
            }
            Sky::Uniform { color } => {
                table.fill(color * environment.sky_intensity);
                if sun_direction.y < -0.02 {
                    sun_light = Vec3::ZERO;
                }
            }
        }
        Self {
            table,
            sun_direction,
            sun_bearing,
            sun_light,
            haze,
        }
    }

    /// Sky radiance towards `dir`, without the sun's disc.
    pub fn radiance(&self, dir: Vec3) -> Vec3 {
        let azimuth = (atan2(dir.z, dir.x) - self.sun_bearing).rem_euclid(TAU);
        let (x, y) = (azimuth / TAU * WIDTH as f32, row_of_height(dir.y) * HEIGHT as f32);
        let (fx, fy) = (x - 0.5, (y - 0.5).clamp(0.0, HEIGHT as f32 - 1.0));
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let xa = (x0 as i32).rem_euclid(WIDTH as i32) as usize;
        let xb = (xa + 1) % WIDTH;
        let ya = y0 as usize;
        let yb = (ya + 1).min(HEIGHT - 1);
        let row = |y: usize| self.table[y * WIDTH + xa].lerp(self.table[y * WIDTH + xb], tx);
        row(ya).lerp(row(yb), ty)
    }

    /// The table as RGBA half floats, for a texture.
    pub fn texels_f16(&self) -> Vec<u16> {
        let mut out = Vec::with_capacity(self.table.len() * 4);
        for texel in &self.table {
            out.extend([texel.x, texel.y, texel.z, 1.0].map(f16_bits));
        }
        out
    }

    /// Nine spherical-harmonic coefficients of the sky's light, convolved with
    /// the cosine lobe and divided by pi, in the order the shader's
    /// `sky_irradiance` reads them. Evaluated for a normal they give the
    /// radiance of a white diffuse surface.
    pub fn irradiance_sh(&self) -> [Vec3; 9] {
        const ROWS: usize = 24;
        const COLUMNS: usize = 48;
        let mut sh = [Vec3::ZERO; 9];
        for row in 0..ROWS {
            // Rows are evenly spaced in the cosine of the polar angle, so every sample has the same weight.
            let y = 1.0 - 2.0 * (row as f32 + 0.5) / ROWS as f32;
            let ring = (1.0 - y * y).max(0.0).sqrt();
            for column in 0..COLUMNS {
                let phi = TAU * (column as f32 + 0.5) / COLUMNS as f32;
                let d = Vec3::new(ring * cos(phi), y, ring * sin(phi));
                let l = self.radiance(d);
                let basis = [
                    0.282_095,
                    0.488_603 * d.y,
                    0.488_603 * d.z,
                    0.488_603 * d.x,
                    1.092_548 * d.x * d.y,
                    1.092_548 * d.y * d.z,
                    0.315_392 * (3.0 * d.z * d.z - 1.0),
                    1.092_548 * d.x * d.z,
                    0.546_274 * (d.x * d.x - d.y * d.y),
                ];
                for (c, b) in sh.iter_mut().zip(basis) {
                    *c += l * b;
                }
            }
        }
        let weight = 4.0 * PI / (ROWS * COLUMNS) as f32;
        // Cosine-lobe convolution per band, divided by pi, times the basis constant.
        let scale = [
            0.282_095,
            (2.0 / 3.0) * 0.488_603,
            (2.0 / 3.0) * 0.488_603,
            (2.0 / 3.0) * 0.488_603,
            0.25 * 1.092_548,
            0.25 * 1.092_548,
            0.25 * 0.315_392,
            0.25 * 1.092_548,
            0.25 * 0.546_274,
        ];
        for (c, s) in sh.iter_mut().zip(scale) {
            *c *= weight * s;
        }
        sh
    }
}

/// The bits of the nearest half float (round to nearest; overflow saturates).
pub(crate) fn f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = bits & 0x007f_ffff;
    if value.is_nan() {
        return sign | 0x7e00;
    }
    if exponent >= 31 {
        // Too large: the largest finite half, so a bright sky never turns into infinity.
        return sign | 0x7bff;
    }
    if exponent <= 0 {
        if exponent < -10 {
            return sign;
        }
        let m = (mantissa | 0x0080_0000) >> (1 - exponent);
        return sign | ((m + 0x1000) >> 13) as u16;
    }
    // Rounding may carry into the exponent, which is the right answer.
    (sign as u32 | ((((exponent as u32) << 10) | (mantissa >> 13)) + ((mantissa >> 12) & 1))) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Sun;

    fn eval(sh: &[Vec3; 9], n: Vec3) -> Vec3 {
        sh[0]
            + sh[1] * n.y
            + sh[2] * n.z
            + sh[3] * n.x
            + sh[4] * (n.x * n.y)
            + sh[5] * (n.y * n.z)
            + sh[6] * (3.0 * n.z * n.z - 1.0)
            + sh[7] * (n.x * n.z)
            + sh[8] * (n.x * n.x - n.y * n.y)
    }

    #[test]
    fn half_floats_round_trip() {
        assert_eq!(f16_bits(0.0), 0);
        assert_eq!(f16_bits(1.0), 0x3c00);
        assert_eq!(f16_bits(-2.0), 0xc000);
        assert_eq!(f16_bits(0.5), 0x3800);
        assert_eq!(f16_bits(65504.0), 0x7bff);
        assert_eq!(f16_bits(1e9), 0x7bff);
        assert_eq!(f16_bits(6.0e-8), 1, "the smallest subnormal");
        assert_eq!(f16_bits(0.1), 0x2e66);
    }

    #[test]
    fn uniform_sky_lights_every_side_equally() {
        let environment = Environment {
            sky: Sky::Uniform {
                color: Vec3::new(0.5, 0.6, 0.7),
            },
            sky_intensity: 2.0,
            ..Default::default()
        };
        let sh = SkyDome::new(&environment).irradiance_sh();
        for n in [Vec3::Y, Vec3::X, Vec3::NEG_Z, Vec3::new(0.6, -0.8, 0.0)] {
            // A white surface under a uniform sky has the sky's radiance.
            assert!((eval(&sh, n) - Vec3::new(1.0, 1.2, 1.4)).length() < 0.02, "{n}");
        }
    }

    #[test]
    fn daylight_matches_the_path_tracers_linear_radiance() {
        use wurld_core::{Camera, Scene};
        use wurld_render::RenderSettings;

        // A tiny field of view samples a clear patch away from the solar disc.
        // Compare before metering or tone mapping can disguise a light scale error.
        let scene = Scene {
            environment: Environment {
                sky_intensity: 1.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let direction = Vec3::new(-0.25, 0.48, -0.8).normalize();
        let settings = RenderSettings {
            width: 1,
            height: 1,
            samples: 1,
            camera: Some(Camera {
                position: Vec3::ZERO,
                target: direction,
                fov: 0.1,
                ..Default::default()
            }),
            ..Default::default()
        };
        let [r, g, b, _] = wurld_render::render(&scene, &settings).get(0, 0);
        let reference = Vec3::new(r, g, b);
        let sky = SkyDome::new(&scene.environment).radiance(direction);
        let error = (sky / reference - Vec3::ONE).abs().max_element();
        assert!(error < 0.03, "realtime {sky}, path traced {reference}");
    }

    #[test]
    fn physical_sky_is_blue_by_day_and_dark_by_night() {
        let sky = |elevation, azimuth| {
            SkyDome::new(&Environment {
                sun: Sun {
                    elevation,
                    azimuth,
                    ..Default::default()
                },
                sky_intensity: 1.0,
                ..Default::default()
            })
        };
        let noon = sky(60.0, 60.0);
        let zenith = noon.radiance(Vec3::Y);
        assert!(zenith.z > zenith.x * 1.8, "{zenith}");
        assert!((0.03..1.0).contains(&zenith.z), "{zenith}");
        assert!(
            (noon.sun_light - Vec3::new(1.0, 0.96, 0.9)).length() < 0.2,
            "{}",
            noon.sun_light
        );
        let sh = noon.irradiance_sh();
        let (up, down) = (eval(&sh, Vec3::Y), eval(&sh, Vec3::NEG_Y));
        assert!(
            up.z > up.x * 1.5 && (0.05..0.6).contains(&up.y),
            "blue light from above: {up}"
        );
        assert!(
            (down.x - down.z).abs() < 0.05 && down.y > 0.05,
            "grey light off the ground: {down}"
        );

        // The glow follows the sun's bearing.
        let dusk = sky(2.0, 90.0);
        let towards = dusk.radiance(Vec3::new(1.0, 0.08, 0.0).normalize());
        let away = dusk.radiance(Vec3::new(-1.0, 0.08, 0.0).normalize());
        assert!(towards.x > away.x * 2.0, "{towards} {away}");
        assert!(towards.x > towards.z, "a low sun reddens the horizon: {towards}");
        assert!(dusk.sun_light.x > dusk.sun_light.z * 2.0, "{}", dusk.sun_light);
        let west = sky(2.0, 270.0);
        assert!((west.radiance(Vec3::new(-1.0, 0.08, 0.0).normalize()) - towards).length() < 1e-3);

        let night = sky(-30.0, 0.0);
        assert!(night.radiance(Vec3::Y).max_element() < 0.01);
        assert_eq!(night.sun_light, Vec3::ZERO);
    }
}
