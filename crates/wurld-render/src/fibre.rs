//! Light scattering from hair: the model of Chiang et al. 2016, "A Practical
//! and Controllable Hair and Fur Model for Production Path Tracing".
//!
//! A fibre reflects light off its surface (R), passes it straight through
//! (TT), and passes it through after one bounce inside (TRT); a last term
//! holds everything after that. Colour comes from the pigment the light
//! crosses on the way.

use std::f32::consts::PI;
use wurld_core::math::{atan2, cos, exp, ln, sin};
use wurld_core::{Fibre, Vec3};

const LOBES: usize = 4;
const IOR: f32 = 1.55;

/// A fibre lit at one hit point.
#[derive(Clone, Copy, Debug)]
pub struct FibreShade {
    /// Along the fibre, towards the viewer across it, and the third axis.
    tangent: Vec3,
    across: Vec3,
    side: Vec3,
    h: f32,
    gamma_t: f32,
    sin_o: f32,
    cos_o: f32,
    /// Attenuation of each lobe.
    ap: [Vec3; LOBES],
    v: [f32; LOBES],
    s: f32,
    tilt: [(f32, f32); 3],
}

fn sqr(x: f32) -> f32 {
    x * x
}

fn safe_sqrt(x: f32) -> f32 {
    x.max(0.0).sqrt()
}

fn asin(x: f32) -> f32 {
    let x = x.clamp(-1.0, 1.0);
    atan2(x, safe_sqrt(1.0 - x * x))
}

/// Unpolarised Fresnel reflectance of a dielectric from outside.
pub fn fresnel(cos_i: f32, ior: f32) -> f32 {
    let c = cos_i.clamp(0.0, 1.0);
    let t = safe_sqrt(1.0 - (1.0 - c * c) / (ior * ior));
    let a = (ior * c - t) / (ior * c + t);
    let b = (c - ior * t) / (c + ior * t);
    0.5 * (a * a + b * b)
}

fn bessel_i0(x: f32) -> f32 {
    let (mut sum, mut term) = (1.0, 1.0);
    let q = x * x * 0.25;
    for i in 1..10 {
        term *= q / (i * i) as f32;
        sum += term;
    }
    sum
}

fn ln_i0(x: f32) -> f32 {
    if x > 12.0 {
        x + 0.5 * (-ln(2.0 * PI) + ln(1.0 / x) + 1.0 / (8.0 * x))
    } else {
        ln(bessel_i0(x))
    }
}

/// The spread along the fibre: a normalised distribution of elevations.
fn along(sin_i: f32, cos_i: f32, sin_o: f32, cos_o: f32, v: f32) -> f32 {
    let a = cos_i * cos_o / v;
    let b = sin_i * sin_o / v;
    if v <= 0.1 {
        exp(ln_i0(a) - b - 1.0 / v + std::f32::consts::LN_2 + ln(1.0 / (2.0 * v)))
    } else {
        let sinh = 0.5 * (exp(1.0 / v) - exp(-1.0 / v));
        exp(-b) * bessel_i0(a) / (sinh * 2.0 * v)
    }
}

fn logistic(x: f32, s: f32) -> f32 {
    let e = exp(-x.abs() / s);
    e / (s * sqr(1.0 + e))
}

fn logistic_cdf(x: f32, s: f32) -> f32 {
    1.0 / (1.0 + exp(-x / s))
}

/// The spread around the fibre, on -PI..PI.
fn around(phi: f32, p: usize, s: f32, gamma_o: f32, gamma_t: f32) -> f32 {
    let mut d = phi - turn(p, gamma_o, gamma_t);
    d -= (d / (2.0 * PI)).round() * 2.0 * PI;
    logistic(d, s) / (logistic_cdf(PI, s) - logistic_cdf(-PI, s))
}

/// How far a perfectly smooth fibre turns light with `p` passes inside.
fn turn(p: usize, gamma_o: f32, gamma_t: f32) -> f32 {
    2.0 * p as f32 * gamma_t - 2.0 * gamma_o + p as f32 * PI
}

/// Absorption per fibre radius of this pigment.
fn absorption(f: &Fibre) -> Vec3 {
    let amount = -ln((1.0 - f.melanin).max(0.0001));
    Vec3::new(0.419, 0.697, 1.37) * (amount * (1.0 - f.redness)) + Vec3::new(0.187, 0.4, 1.05) * (amount * f.redness)
}

/// Absorption that makes a mass of fibres look `color`, by the paper's fit.
fn dye(color: Vec3, bn: f32) -> Vec3 {
    let k =
        5.969 - 0.215 * bn + 2.532 * bn * bn - 10.73 * bn * bn * bn + 5.574 * sqr(bn * bn) + 0.245 * sqr(bn * bn) * bn;
    let c = color.clamp(Vec3::splat(0.002), Vec3::ONE);
    let s = Vec3::new(ln(c.x), ln(c.y), ln(c.z)) / k;
    s * s
}

impl FibreShade {
    /// `tint` dyes the fibre on top of its pigment; white leaves it as it is.
    /// `tangent` runs along the fibre, `normal` is the round surface's normal
    /// at the hit, and `wo` points back to the viewer. All are unit length.
    pub fn new(f: &Fibre, tint: Vec3, tangent: Vec3, normal: Vec3, wo: Vec3) -> Self {
        let sin_o = wo.dot(tangent).clamp(-1.0, 1.0);
        let cos_o = safe_sqrt(1.0 - sin_o * sin_o);
        let across = (wo - tangent * sin_o).normalize_or(tangent.any_orthonormal_vector());
        let side = tangent.cross(across);
        let h = normal.dot(side).clamp(-0.999, 0.999);
        let gamma_t = {
            let etap = safe_sqrt(IOR * IOR - sin_o * sin_o) / cos_o.max(1e-4);
            asin(h / etap)
        };
        let cos_t = safe_sqrt(1.0 - sqr(sin_o / IOR));
        let t = {
            let k = (absorption(f) + dye(tint, f.radial_roughness)) * (2.0 * cos(gamma_t) / cos_t.max(1e-4));
            Vec3::new(exp(-k.x), exp(-k.y), exp(-k.z))
        };
        let fr = fresnel(cos_o * safe_sqrt(1.0 - h * h), IOR);
        let tt = t * sqr(1.0 - fr);
        let trt = tt * t * fr;
        let ap = [Vec3::splat(fr), tt, trt, trt * fr * t / (Vec3::ONE - t * fr)];

        let bm = f.roughness.clamp(0.02, 1.0);
        let v0 = sqr(0.726 * bm + 0.812 * bm * bm + 3.7 * wurld_core::math::pow(bm, 20.0));
        let bn = f.radial_roughness.clamp(0.02, 1.0);
        let s = (PI / 8.0f32).sqrt() * (0.265 * bn + 1.194 * bn * bn + 5.372 * wurld_core::math::pow(bn, 22.0));
        let a = f.tilt.to_radians();
        let tilt = [2.0, -1.0, -4.0].map(|k: f32| (sin(a * k), cos(a * k)));
        Self {
            tangent,
            across,
            side,
            h,
            gamma_t,
            sin_o,
            cos_o,
            ap,
            v: [v0, 0.25 * v0, 4.0 * v0, 4.0 * v0],
            s,
            tilt,
        }
    }

    fn tilted(&self, p: usize) -> (f32, f32) {
        match self.tilt.get(p) {
            Some(&(s, c)) => (self.sin_o * c - self.cos_o * s, (self.cos_o * c + self.sin_o * s).abs()),
            None => (self.sin_o, self.cos_o),
        }
    }

    fn lobe_chances(&self) -> [f32; LOBES] {
        let y = self.ap.map(|a| a.x * 0.2126 + a.y * 0.7152 + a.z * 0.0722 + 1e-5);
        let sum: f32 = y.iter().sum();
        y.map(|v| v / sum)
    }

    /// Reflected radiance per unit of irradiance across the fibre, times the
    /// cosine, for light from `wi`; and the density with which
    /// [`FibreShade::sample`] picks `wi`.
    pub fn eval(&self, wi: Vec3) -> (Vec3, f32) {
        let sin_i = wi.dot(self.tangent).clamp(-1.0, 1.0);
        let cos_i = safe_sqrt(1.0 - sin_i * sin_i);
        let phi = -atan2(wi.dot(self.side), wi.dot(self.across));
        let gamma_o = asin(self.h);
        let chance = self.lobe_chances();
        let (mut f, mut pdf) = (Vec3::ZERO, 0.0);
        for p in 0..LOBES {
            let (so, co) = self.tilted(p);
            let m = along(sin_i, cos_i, so, co, self.v[p]);
            let n = if p == LOBES - 1 {
                1.0 / (2.0 * PI)
            } else {
                around(phi, p, self.s, gamma_o, self.gamma_t)
            };
            f += self.ap[p] * (m * n);
            pdf += chance[p] * m * n;
        }
        (f, pdf)
    }

    /// Picks a direction from three random numbers. Returns it with
    /// [`FibreShade::eval`]'s value and density.
    pub fn sample(&self, pick: f32, u: f32, w: [f32; 2]) -> (Vec3, Vec3, f32) {
        let chance = self.lobe_chances();
        let (mut p, mut left) = (0, pick);
        while p < LOBES - 1 && left >= chance[p] {
            left -= chance[p];
            p += 1;
        }
        let (so, co) = self.tilted(p);
        let v = self.v[p];
        let u0 = u.max(1e-5);
        let cos_t = 1.0 + v * ln(u0 + (1.0 - u0) * exp(-2.0 / v));
        let sin_t = safe_sqrt(1.0 - cos_t * cos_t);
        let sin_i = (-cos_t * so + sin_t * cos(2.0 * PI * w[0]) * co).clamp(-1.0, 1.0);
        let cos_i = safe_sqrt(1.0 - sin_i * sin_i);
        let phi = if p == LOBES - 1 {
            2.0 * PI * w[1]
        } else {
            let (a, b) = (logistic_cdf(-PI, self.s), logistic_cdf(PI, self.s));
            let x = -self.s * ln(1.0 / (a + w[1].clamp(1e-5, 1.0 - 1e-5) * (b - a)) - 1.0);
            turn(p, asin(self.h), self.gamma_t) + x.clamp(-PI, PI)
        };
        let wi = self.tangent * sin_i + (self.across * cos(phi) - self.side * sin(phi)) * cos_i;
        let (f, pdf) = self.eval(wi);
        (wi, f, pdf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wurld_core::Rng;

    fn shades(melanin: f32, count: usize, mut each: impl FnMut(&FibreShade, &mut Rng)) {
        let mut rng = Rng::new(5);
        for _ in 0..count {
            let f = Fibre {
                melanin,
                roughness: 0.3 + 0.5 * rng.f32(),
                radial_roughness: 0.3 + 0.5 * rng.f32(),
                ..Default::default()
            };
            let z = 1.6 * rng.f32() - 0.8;
            let wo = Vec3::new(z, safe_sqrt(1.0 - z * z), 0.0);
            // A normal somewhere on the side that faces the viewer.
            let g = (rng.f32() - 0.5) * 3.0;
            let normal = Vec3::new(0.0, cos(g), sin(g));
            each(&FibreShade::new(&f, Vec3::ONE, Vec3::X, normal, wo), &mut rng);
        }
    }

    #[test]
    fn a_white_fibre_loses_no_light() {
        let (mut sum, n) = (0.0f64, 60_000);
        shades(0.0, n, |s, rng| {
            let (_, f, pdf) = s.sample(rng.f32(), rng.f32(), [rng.f32(), rng.f32()]);
            sum += (f.x / pdf) as f64;
        });
        let mean = sum / n as f64;
        assert!((mean - 1.0).abs() < 0.02, "reflects {mean} of the light");
    }

    #[test]
    fn sampling_density_integrates_to_one() {
        let (mut sum, n) = (0.0f64, 300_000);
        shades(0.5, n, |s, rng| {
            let z = 2.0 * rng.f32() - 1.0;
            let a = 2.0 * PI * rng.f32();
            let r = safe_sqrt(1.0 - z * z);
            sum += (s.eval(Vec3::new(z, r * cos(a), r * sin(a))).1 * 4.0 * PI) as f64;
        });
        let mean = sum / n as f64;
        assert!((mean - 1.0).abs() < 0.03, "integrates to {mean}");
    }
}
