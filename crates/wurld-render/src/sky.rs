//! The sky dome and the sun: a single-scattering atmosphere (after Nishita)
//! baked to a small table, which is also what sky light is sampled from.

use std::f32::consts::{PI, TAU};
use wurld_core::math::{atan2, cos, exp, pow, sin};
use wurld_core::{Environment, Sky, Vec3};

pub(crate) const WIDTH: usize = 256;
pub(crate) const HEIGHT: usize = 128;

const EARTH: f32 = 6_360_000.0;
const TOP: f32 = 6_420_000.0;
const RAYLEIGH: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
const RAYLEIGH_HEIGHT: f32 = 8000.0;
const MIE_HEIGHT: f32 = 1200.0;
const OZONE: Vec3 = Vec3::new(0.65e-6, 1.88e-6, 0.085e-6);
/// Single scattering leaves out light scattered twice or more and light the ground sends back
/// up, which together about double a clear sky and are whiter than the first scattering. With
/// this the sky lights level ground with about a sixth of what the sun does when it stands
/// high, and the zenith is about a tenth as bright as a white card in the sun, as measured
/// skies are (CIE clear sky, 100 klx of sun and 15 to 20 klx of sky).
const MULTIPLE_SCATTERING: Vec3 = Vec3::new(2.0, 2.2, 2.5);

/// Mie scattering per metre at sea level for a turbidity.
fn mie_coefficient(turbidity: f32) -> f32 {
    3.2e-6 * pow((turbidity - 1.0).max(0.05), 1.4)
}

/// The height (sine of the elevation) at a row coordinate in 0..1. Rows are
/// even in the signed square root of the height, which is cheap to invert.
fn height_of_row(v: f32) -> f32 {
    let s = 2.0 * v - 1.0;
    s * s.abs()
}

fn row_of_height(y: f32) -> f32 {
    0.5 + 0.5 * y.abs().min(1.0).sqrt().copysign(y)
}

/// Distance along a ray from radius `r` (cosine `mu` to the zenith) to the sphere of `radius`.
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
        // Blocked by the planet.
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
        // Steps grow with distance: the air near the eye matters most at the horizon.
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

/// The environment as renderers need it.
pub struct SkyDome {
    pub(crate) table: Vec<Vec3>,
    /// The sky as it lights the scene: with the cloud layer in front, when there is one.
    pub(crate) lit: Option<Vec<Vec3>>,
    /// Cumulative probability over texels, row by row.
    pub(crate) cdf: Vec<f32>,
    /// Probability of each texel.
    pub(crate) weights: Vec<f32>,
    pub(crate) total: f32,
    pub sun_direction: Vec3,
    /// Radiance of the sun's disc. Zero when the sun is off or below the horizon.
    pub sun_radiance: Vec3,
    /// Cosine of the disc's angular radius.
    pub sun_cos: f32,
    pub sun_solid_angle: f32,
    /// Extinction per metre of the clear air near the ground, for aerial perspective.
    pub haze: Vec3,
    /// Mean radiance of the upper half of the sky, without the sun's disc.
    pub mean: Vec3,
    /// Mean radiance of the sky within about 35 degrees of straight up.
    pub overhead: Vec3,
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

impl SkyDome {
    pub fn new(environment: &Environment) -> Self {
        let sun = environment.sun;
        let sun_direction = sun.direction();
        let radius = (sun.size.clamp(0.05, 90.0) * 0.5).to_radians();
        let sun_cos = cos(radius);
        let sun_solid_angle = TAU * (1.0 - sun_cos);
        // On this scale a white surface facing the full sun has radiance 1.
        let mut sun_irradiance = sun.color * sun.intensity * PI;
        let mut haze = Vec3::ZERO;
        let mut table = vec![Vec3::ZERO; WIDTH * HEIGHT];
        let direction = |x: f32, y: f32| -> Vec3 {
            let up = height_of_row(y / HEIGHT as f32);
            let flat = (1.0 - up * up).max(0.0).sqrt();
            let azimuth = x / WIDTH as f32 * TAU;
            Vec3::new(flat * cos(azimuth), up, flat * sin(azimuth))
        };
        match environment.sky {
            Sky::Physical { turbidity, ground } => {
                let air = Atmosphere {
                    mie: mie_coefficient(turbidity),
                };
                haze = RAYLEIGH + Vec3::splat(air.mie);
                let origin = Vec3::new(0.0, EARTH + 2.0, 0.0);
                // The sun reddens as it sinks; overhead it keeps its own colour.
                let overhead = air.transmittance(air.depth(origin, Vec3::Y, 16).expect("up is clear"));
                let low = Vec3::new(sun_direction.x, sun_direction.y.max(0.0), sun_direction.z).normalize();
                let towards_sun = air.depth(origin, low, 32).map_or(Vec3::ZERO, |d| air.transmittance(d));
                sun_irradiance *= towards_sun / overhead;
                if sun_direction.y < -0.02 {
                    sun_irradiance = Vec3::ZERO;
                }
                // The sky stays bright when weather dims the direct sun: the air above is still lit.
                let above = sun.color * PI / overhead * MULTIPLE_SCATTERING * environment.sky_intensity;
                for y in HEIGHT / 2..HEIGHT {
                    for x in 0..WIDTH {
                        let dir = direction(x as f32 + 0.5, y as f32 + 0.5);
                        table[y * WIDTH + x] = air.scatter(dir, sun_direction) * above;
                    }
                }
                // Below the horizon: ground lit by sun and sky, hazing into the horizon colour.
                let sky_light: Vec3 =
                    (0..WIDTH).map(|x| table[(HEIGHT * 3 / 4) * WIDTH + x]).sum::<Vec3>() / WIDTH as f32 * PI;
                let lit = ground * (sun_irradiance * sun_direction.y.max(0.0) + sky_light) / PI;
                for y in 0..HEIGHT / 2 {
                    for x in 0..WIDTH {
                        let dir = direction(x as f32 + 0.5, y as f32 + 0.5);
                        let horizon = table[(HEIGHT / 2) * WIDTH + x];
                        let blend = exp(dir.y * 18.0);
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
                    let up = direction(0.5, y as f32 + 0.5).y;
                    let colour = if up >= 0.0 {
                        horizon.lerp(zenith, pow(up, 0.6))
                    } else {
                        horizon.lerp(ground, pow(-up, 0.4).min(1.0))
                    };
                    table[y * WIDTH..(y + 1) * WIDTH].fill(colour * environment.sky_intensity);
                }
            }
            Sky::Uniform { color } => table.fill(color * environment.sky_intensity),
        }

        let (mut mean, mut overhead) = (Vec3::ZERO, Vec3::ZERO);
        let (mut solid_total, mut overhead_total) = (0.0, 0.0);
        for y in HEIGHT / 2..HEIGHT {
            let solid = Self::texel_solid_angle(y);
            let high = direction(0.5, y as f32 + 0.5).y > 0.82;
            for x in 0..WIDTH {
                mean += table[y * WIDTH + x] * solid;
                solid_total += solid;
                if high {
                    overhead += table[y * WIDTH + x] * solid;
                    overhead_total += solid;
                }
            }
        }
        mean /= solid_total;
        let overhead = if overhead_total > 0.0 {
            overhead / overhead_total
        } else {
            mean
        };

        let (cdf, weights, total) = Self::distribution(&table);
        Self {
            table,
            lit: None,
            cdf,
            weights,
            total,
            sun_direction,
            sun_radiance: if sun.intensity > 0.0 {
                sun_irradiance / sun_solid_angle
            } else {
                Vec3::ZERO
            },
            sun_cos,
            sun_solid_angle,
            haze,
            mean,
            overhead,
        }
    }

    /// The table as a distribution to draw directions from: cumulative weights, weights, and their sum.
    fn distribution(table: &[Vec3]) -> (Vec<f32>, Vec<f32>, f32) {
        // Sum in double precision: texels at the horizon are tiny next to the running total.
        let mut cdf = Vec::with_capacity(WIDTH * HEIGHT);
        let mut weights = Vec::with_capacity(WIDTH * HEIGHT);
        let mut total = 0.0f64;
        for y in 0..HEIGHT {
            let solid = Self::texel_solid_angle(y);
            for x in 0..WIDTH {
                let weight = (luminance(table[y * WIDTH + x]) + 1e-6) * solid;
                weights.push(weight);
                total += weight as f64;
                cdf.push(total as f32);
            }
        }
        let total = total as f32;
        for weight in &mut weights {
            *weight /= total;
        }
        (cdf, weights, total)
    }

    /// Puts the cloud layer, as seen from `eye`, in front of the sky that lights the scene:
    /// an overcast sky then lights grey and soft, and a bright cloud lights what faces it.
    /// What the camera sees of the sky itself ([`SkyDome::radiance`]) stays clear, because
    /// there the clouds are traced.
    pub fn add_clouds(&mut self, clouds: &crate::media::CloudLayer, eye: Vec3) {
        let sun = self.sun_radiance * self.sun_solid_angle;
        let mut lit = self.table.clone();
        for y in HEIGHT / 2..HEIGHT {
            let up = height_of_row((y as f32 + 0.5) / HEIGHT as f32);
            let flat = (1.0 - up * up).max(0.0).sqrt();
            for x in 0..WIDTH {
                let azimuth = (x as f32 + 0.5) / WIDTH as f32 * TAU;
                let dir = Vec3::new(flat * cos(azimuth), up, flat * sin(azimuth));
                let seen = clouds.march(eye, dir, f32::MAX, 0.5, false, dir.dot(self.sun_direction));
                let texel = &mut lit[y * WIDTH + x];
                *texel = *texel * seen.through + sun * seen.sun + self.mean * seen.ambient + self.overhead * seen.above;
            }
        }
        (self.cdf, self.weights, self.total) = Self::distribution(&lit);
        self.lit = Some(lit);
    }

    fn texel_solid_angle(y: usize) -> f32 {
        (height_of_row((y + 1) as f32 / HEIGHT as f32) - height_of_row(y as f32 / HEIGHT as f32)) * (TAU / WIDTH as f32)
    }

    fn coordinates(dir: Vec3) -> (f32, f32) {
        let mut azimuth = atan2(dir.z, dir.x);
        if azimuth < 0.0 {
            azimuth += TAU;
        }
        (azimuth / TAU * WIDTH as f32, row_of_height(dir.y) * HEIGHT as f32)
    }

    /// Sky radiance towards `dir`, without the sun's disc and without clouds.
    pub fn radiance(&self, dir: Vec3) -> Vec3 {
        Self::lookup(&self.table, dir)
    }

    /// The light arriving from `dir`: the sky with the cloud layer in front, without the sun's disc.
    pub fn light(&self, dir: Vec3) -> Vec3 {
        Self::lookup(self.lit.as_ref().unwrap_or(&self.table), dir)
    }

    fn lookup(table: &[Vec3], dir: Vec3) -> Vec3 {
        let (x, y) = Self::coordinates(dir);
        let (fx, fy) = (x - 0.5, (y - 0.5).clamp(0.0, HEIGHT as f32 - 1.0));
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let xa = (x0 as i32).rem_euclid(WIDTH as i32) as usize;
        let xb = (xa + 1) % WIDTH;
        let ya = y0 as usize;
        let yb = (ya + 1).min(HEIGHT - 1);
        let row = |y: usize| table[y * WIDTH + xa].lerp(table[y * WIDTH + xb], tx);
        row(ya).lerp(row(yb), ty)
    }

    /// Whether `dir` looks at the sun's disc.
    pub fn in_sun(&self, dir: Vec3) -> bool {
        self.sun_radiance != Vec3::ZERO && dir.dot(self.sun_direction) >= self.sun_cos
    }

    /// A direction towards the sun's disc. The density is `1 / sun_solid_angle`.
    pub fn sample_sun(&self, u: [f32; 2]) -> Vec3 {
        let cos_t = 1.0 - u[0] * (1.0 - self.sun_cos);
        let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
        let phi = TAU * u[1];
        let (t, b) = basis(self.sun_direction);
        (t * (cos(phi) * sin_t) + b * (sin(phi) * sin_t) + self.sun_direction * cos_t).normalize()
    }

    /// A direction chosen in proportion to sky brightness, and its density per steradian.
    pub fn sample(&self, u: [f32; 2]) -> (Vec3, f32) {
        let target = u[0] * self.total;
        let index = self.cdf.partition_point(|&c| c <= target).min(self.cdf.len() - 1);
        let below = if index == 0 { 0.0 } else { self.cdf[index - 1] };
        // Reuse the leftover of the first number to place the point inside the texel.
        let across = ((target - below) / (self.weights[index] * self.total)).clamp(0.0, 0.999_999);
        let (x, y) = (index % WIDTH, index / WIDTH);
        let (h0, h1) = (
            height_of_row(y as f32 / HEIGHT as f32),
            height_of_row((y + 1) as f32 / HEIGHT as f32),
        );
        let s = h0 + (h1 - h0) * u[1];
        let c = (1.0 - s * s).max(0.0).sqrt();
        let azimuth = (x as f32 + across) / WIDTH as f32 * TAU;
        let dir = Vec3::new(c * cos(azimuth), s, c * sin(azimuth));
        (dir, self.weights[index] / Self::texel_solid_angle(y))
    }

    /// The density with which [`SkyDome::sample`] picks `dir`.
    pub fn pdf(&self, dir: Vec3) -> f32 {
        let (x, y) = Self::coordinates(dir);
        let (x, y) = ((x as usize).min(WIDTH - 1), (y as usize).min(HEIGHT - 1));
        self.weights[y * WIDTH + x] / Self::texel_solid_angle(y)
    }
}

/// Two unit vectors perpendicular to `n` and each other.
pub fn basis(n: Vec3) -> (Vec3, Vec3) {
    let sign = 1.0f32.copysign(n.z);
    let a = -1.0 / (sign + n.z);
    let b = n.x * n.y * a;
    (
        Vec3::new(1.0 + sign * n.x * n.x * a, sign * b, -sign * n.x),
        Vec3::new(b, sign + n.y * n.y * a, -n.y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::Sampler;
    use wurld_core::Sun;

    fn noon() -> Environment {
        Environment {
            sky_intensity: 1.0,
            ..Default::default()
        }
    }

    #[test]
    fn clear_sky_is_blue_above_and_pale_at_the_horizon() {
        let sky = SkyDome::new(&noon());
        let zenith = sky.radiance(Vec3::Y);
        assert!(zenith.z > zenith.x * 1.8, "{zenith}");
        let north = sky.radiance(Vec3::new(0.0, 0.03, 1.0).normalize());
        assert!(luminance(north) > luminance(zenith), "the horizon is brighter");
        assert!(north.z / north.x < zenith.z / zenith.x, "and less blue");
        // Sky light on the ground is a modest fraction of sunlight.
        let mut irradiance = Vec3::ZERO;
        let n = 4000;
        for i in 0..n {
            let [a, b] = Sampler::new(1, 2, i).next2();
            let (t, bt) = basis(Vec3::Y);
            let r = a.sqrt();
            let d = t * (r * cos(TAU * b)) + bt * (r * sin(TAU * b)) + Vec3::Y * (1.0 - a).sqrt();
            irradiance += sky.radiance(d) * PI / n as f32;
        }
        let sun = sky.sun_radiance * sky.sun_solid_angle * sky.sun_direction.y;
        let ratio = luminance(irradiance) / luminance(sun);
        assert!((0.08..0.4).contains(&ratio), "sky/sun = {ratio}");
    }

    #[test]
    fn low_sun_is_red_and_night_is_dark() {
        let at = |elevation: f32| {
            SkyDome::new(&Environment {
                sun: Sun {
                    elevation,
                    ..Default::default()
                },
                ..noon()
            })
        };
        let (high, low, night) = (at(60.0), at(3.0), at(-25.0));
        let warmth = |c: Vec3| c.x / c.z.max(1e-9);
        assert!(warmth(low.sun_radiance) > 2.0 * warmth(high.sun_radiance));
        assert_eq!(night.sun_radiance, Vec3::ZERO);
        assert!(luminance(night.radiance(Vec3::Y)) < 0.002 * luminance(high.radiance(Vec3::Y)));
    }

    #[test]
    fn sampling_matches_its_density() {
        let sky = SkyDome::new(&noon());
        // E[1 / pdf] over samples is the solid angle of the sphere.
        let mut sum = 0.0f64;
        let n = 20_000;
        for i in 0..n {
            let (dir, pdf) = sky.sample(Sampler::new(3, 4, i).next2());
            assert!((dir.length() - 1.0).abs() < 1e-4);
            let again = sky.pdf(dir);
            assert!((again - pdf).abs() <= pdf * 0.02 + 1e-6, "{pdf} vs {again}");
            sum += 1.0 / pdf as f64;
        }
        let sphere = sum / n as f64;
        assert!((sphere - 4.0 * std::f64::consts::PI).abs() < 0.8, "{sphere}");
        let uniform = SkyDome::new(&Environment {
            sky: Sky::Uniform { color: Vec3::ONE },
            ..noon()
        });
        assert!((uniform.radiance(Vec3::new(0.3, -0.8, 0.1).normalize()) - Vec3::ONE).length() < 1e-5);
        assert!((uniform.pdf(Vec3::X) - 1.0 / (4.0 * PI)).abs() < 1e-3);
    }
}
