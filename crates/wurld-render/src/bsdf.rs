//! The principled surface: diffuse, thin translucency, GGX reflection for
//! dielectrics and metals, glass, a clear coat and cloth sheen. Directions are in the shading frame,
//! where the normal is +Z, and point away from the surface.

use std::f32::consts::{PI, TAU};
use wurld_core::Vec3;
use wurld_core::math::{cos, pow, sin};

#[derive(Clone, Copy, Debug)]
pub struct Bsdf {
    pub base: Vec3,
    /// GGX alpha (roughness squared).
    pub alpha: f32,
    pub metallic: f32,
    pub transmission: f32,
    /// Index of refraction on the far side over the near side.
    pub eta: f32,
    pub subsurface: f32,
    pub subsurface_color: Vec3,
    /// Reflectance at normal incidence of the dielectric coat.
    pub f0: f32,
    /// Amount and GGX alpha of a clear second reflection on top.
    pub coat: f32,
    pub coat_alpha: f32,
    /// Amount and roughness of the light caught by fuzz at grazing angles.
    pub sheen: f32,
    pub sheen_roughness: f32,
    /// Light that is not reflected goes into the solid: there is no diffuse
    /// lobe, and [`BsdfSample::entered`] says when a path goes in.
    pub deep: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct BsdfSample {
    pub wi: Vec3,
    /// BSDF times cosine over density.
    pub weight: Vec3,
    /// Density per steradian; meaningless when `delta`.
    pub pdf: f32,
    /// A mirror-like event that light sampling cannot find.
    pub delta: bool,
    /// The path went through glass.
    pub refracted: bool,
    /// The path went into a deep surface. `wi` and `pdf` mean nothing then.
    pub entered: bool,
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

fn schlick(f0: Vec3, cos_theta: f32) -> Vec3 {
    let m = (1.0 - cos_theta).clamp(0.0, 1.0);
    let m5 = m * m * m * m * m;
    // Grazing reflectance fades out with f0, so a surface without gloss has none at all.
    let f90 = (f0.max_element() * 50.0).min(1.0);
    f0 + (Vec3::splat(f90) - f0) * m5
}

/// Unpolarised Fresnel reflectance of a dielectric. `eta` is transmitted over incident index.
pub fn fresnel_dielectric(cos_i: f32, eta: f32) -> f32 {
    let sin2_t = (1.0 - cos_i * cos_i) / (eta * eta);
    if sin2_t >= 1.0 {
        return 1.0;
    }
    let cos_t = (1.0 - sin2_t).sqrt();
    let rs = (cos_i - eta * cos_t) / (cos_i + eta * cos_t);
    let rp = (eta * cos_i - cos_t) / (eta * cos_i + cos_t);
    0.5 * (rs * rs + rp * rp)
}

fn ggx_d(h: Vec3, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = h.z * h.z * (a2 - 1.0) + 1.0;
    a2 / (PI * d * d)
}

fn ggx_lambda(w: Vec3, alpha: f32) -> f32 {
    let cos2 = w.z * w.z;
    if cos2 <= 0.0 {
        return f32::MAX;
    }
    let tan2 = (1.0 - cos2).max(0.0) / cos2;
    0.5 * ((1.0 + alpha * alpha * tan2).sqrt() - 1.0)
}

/// A microfacet normal visible from `wo` (Heitz 2018).
fn sample_vndf(wo: Vec3, alpha: f32, u: [f32; 2]) -> Vec3 {
    let vh = Vec3::new(alpha * wo.x, alpha * wo.y, wo.z).normalize();
    let len2 = vh.x * vh.x + vh.y * vh.y;
    let t1 = if len2 > 1e-12 {
        Vec3::new(-vh.y, vh.x, 0.0) / len2.sqrt()
    } else {
        Vec3::X
    };
    let t2 = vh.cross(t1);
    let r = u[0].sqrt();
    let phi = TAU * u[1];
    let a = r * cos(phi);
    let mut b = r * sin(phi);
    let s = 0.5 * (1.0 + vh.z);
    b = (1.0 - s) * (1.0 - a * a).max(0.0).sqrt() + s * b;
    let nh = t1 * a + t2 * b + vh * (1.0 - a * a - b * b).max(0.0).sqrt();
    Vec3::new(alpha * nh.x, alpha * nh.y, nh.z.max(1e-6)).normalize()
}

pub fn cosine_hemisphere(u: [f32; 2]) -> Vec3 {
    let r = u[0].sqrt();
    let phi = TAU * u[1];
    Vec3::new(r * cos(phi), r * sin(phi), (1.0 - u[0]).max(0.0).sqrt())
}

/// GGX reflection without its Fresnel factor, times the cosine, and its sampling density.
fn gloss(wo: Vec3, wi: Vec3, h: Vec3, alpha: f32) -> (f32, f32) {
    let d = ggx_d(h, alpha);
    let (lo, li) = (ggx_lambda(wo, alpha), ggx_lambda(wi, alpha));
    (d / (1.0 + lo + li) / (4.0 * wo.z), d / (1.0 + lo) / (4.0 * wo.z))
}

/// The cloth lobe of Estevez and Kulla 2017 with the visibility of Neubelt and Pettineo 2013, times the cosine.
fn fuzz(wo: Vec3, wi: Vec3, h: Vec3, roughness: f32) -> f32 {
    let inv = 1.0 / (roughness * roughness).max(0.01);
    let d = (2.0 + inv) * pow((1.0 - h.z * h.z).max(0.0), inv * 0.5) / TAU;
    d * wi.z / (4.0 * (wi.z + wo.z - wi.z * wo.z)).max(1e-4)
}

impl Default for Bsdf {
    /// A white matt surface.
    fn default() -> Self {
        Self {
            base: Vec3::ONE,
            alpha: 1.0,
            metallic: 0.0,
            transmission: 0.0,
            eta: 1.0,
            subsurface: 0.0,
            subsurface_color: Vec3::ONE,
            f0: 0.0,
            coat: 0.0,
            coat_alpha: 0.01,
            sheen: 0.0,
            sheen_roughness: 0.5,
            deep: false,
        }
    }
}

impl Bsdf {
    /// Share of light the coat takes before anything else happens.
    fn coat_share(&self, cos_o: f32) -> f32 {
        if self.coat > 0.0 {
            self.coat * schlick(Vec3::splat(self.f0), cos_o).x
        } else {
            0.0
        }
    }

    /// Probability of sampling the coat.
    fn coat_probability(&self, cos_o: f32) -> f32 {
        if self.coat > 0.0 {
            (self.coat_share(cos_o) * 1.5 + 0.05).min(0.6)
        } else {
            0.0
        }
    }

    fn glass(&self) -> f32 {
        (1.0 - self.metallic) * self.transmission
    }

    fn f0(&self) -> Vec3 {
        Vec3::splat(self.f0).lerp(self.base, self.metallic)
    }

    /// Probability of the specular lobe among the two smooth lobes.
    fn specular_probability(&self, wo: Vec3) -> f32 {
        let spec = luminance(schlick(self.f0(), wo.z));
        let diffuse = (1.0 - self.metallic) * luminance(self.base) * (1.0 - self.f0);
        if self.deep {
            // A walk costs far more than a reflection, and highlights are what shows noise.
            (spec * 1.5 + 0.12).min(0.7)
        } else if spec <= 0.0 {
            0.0
        } else if diffuse <= 0.0 {
            1.0
        } else {
            (spec / (spec + diffuse)).clamp(0.1, 0.9)
        }
    }

    /// Whether light sampling can contribute at all.
    pub fn has_smooth_lobes(&self) -> bool {
        self.glass() < 1.0
    }

    /// BSDF times the cosine of `wi`, and the density of sampling `wi`, for
    /// the lobes that are not mirror-like. `wo.z` must be positive.
    pub fn eval(&self, wo: Vec3, wi: Vec3) -> (Vec3, f32) {
        let scale = 1.0 - self.glass();
        if scale <= 0.0 || wo.z <= 0.0 || wi.z == 0.0 {
            return (Vec3::ZERO, 0.0);
        }
        let p_spec = self.specular_probability(wo);
        let diffuse = (1.0 - self.metallic) * (1.0 - schlick(Vec3::splat(self.f0), wo.z).x);
        let cos_i = wi.z.abs();
        if wi.z < 0.0 {
            if self.deep {
                return (Vec3::ZERO, 0.0);
            }
            let f = self.base * self.subsurface_color * (diffuse * self.subsurface * cos_i / PI);
            let under = 1.0 - self.coat_probability(wo.z);
            return (
                f * scale * (1.0 - self.coat_share(wo.z)),
                scale * under * (1.0 - p_spec) * self.subsurface * cos_i / PI,
            );
        }
        let (mut f, mut pdf) = if self.deep {
            (Vec3::ZERO, 0.0)
        } else {
            (
                self.base * (diffuse * (1.0 - self.subsurface) * cos_i / PI),
                (1.0 - p_spec) * (1.0 - self.subsurface) * cos_i / PI,
            )
        };
        if p_spec > 0.0 {
            let h = (wo + wi).normalize();
            let (value, density) = gloss(wo, wi, h, self.alpha);
            f += schlick(self.f0(), wo.dot(h)) * value;
            pdf += p_spec * density;
        }
        if self.sheen > 0.0 {
            f += Vec3::splat(self.sheen * fuzz(wo, wi, (wo + wi).normalize(), self.sheen_roughness));
        }
        if self.coat > 0.0 {
            let h = (wo + wi).normalize();
            let (value, density) = gloss(wo, wi, h, self.coat_alpha);
            let p_coat = self.coat_probability(wo.z);
            f = f * (1.0 - self.coat_share(wo.z)) + Vec3::splat(self.coat_share(wo.dot(h)) * value);
            pdf = pdf * (1.0 - p_coat) + p_coat * density;
        }
        (f * scale, pdf * scale)
    }

    /// Picks an incoming direction. `pick` chooses the lobe.
    pub fn sample(&self, wo: Vec3, u: [f32; 2], mut pick: f32) -> Option<BsdfSample> {
        if wo.z <= 0.0 {
            return None;
        }
        let glass = self.glass();
        if pick < glass {
            pick /= glass;
            let h = if self.alpha > 0.003 {
                sample_vndf(wo, self.alpha, u)
            } else {
                Vec3::Z
            };
            let cos_o = wo.dot(h);
            let reflectance = fresnel_dielectric(cos_o, self.eta);
            // Shadowing of the microfacets; with visible-normal sampling the weight is G2 / G1.
            let shadow = |wi: Vec3| {
                (1.0 + ggx_lambda(wo, self.alpha)) / (1.0 + ggx_lambda(wo, self.alpha) + ggx_lambda(wi, self.alpha))
            };
            if pick < reflectance {
                let wi = h * (2.0 * cos_o) - wo;
                return (wi.z > 0.0).then(|| BsdfSample {
                    wi,
                    weight: Vec3::splat(shadow(wi)),
                    pdf: 0.0,
                    delta: true,
                    refracted: false,
                    entered: false,
                });
            }
            let sin2_t = (1.0 - cos_o * cos_o) / (self.eta * self.eta);
            let cos_t = (1.0 - sin2_t).max(0.0).sqrt();
            let wi = (h * (cos_o / self.eta - cos_t) - wo / self.eta).normalize();
            return (wi.z < 0.0).then(|| BsdfSample {
                wi,
                // Half the tint on the way in and half on the way out.
                weight: Vec3::new(self.base.x.sqrt(), self.base.y.sqrt(), self.base.z.sqrt()) * shadow(wi),
                pdf: 0.0,
                delta: true,
                refracted: true,
                entered: false,
            });
        }
        pick = (pick - glass) / (1.0 - glass);
        let p_spec = self.specular_probability(wo);
        let p_coat = self.coat_probability(wo.z);
        let coated = pick < p_coat;
        if !coated {
            pick = (pick - p_coat) / (1.0 - p_coat);
        }
        if self.deep && !coated && pick >= p_spec {
            let into = (1.0 - self.coat_share(wo.z)) * (1.0 - schlick(self.f0(), wo.z).x);
            return Some(BsdfSample {
                wi: -Vec3::Z,
                weight: Vec3::splat(into / ((1.0 - p_coat) * (1.0 - p_spec) * (1.0 - glass))),
                pdf: 0.0,
                delta: false,
                refracted: false,
                entered: true,
            });
        }
        let wi = if coated {
            let h = sample_vndf(wo, self.coat_alpha, u);
            h * (2.0 * wo.dot(h)) - wo
        } else if pick < p_spec {
            let h = sample_vndf(wo, self.alpha, u);
            h * (2.0 * wo.dot(h)) - wo
        } else {
            let through = (pick - p_spec) / (1.0 - p_spec) < self.subsurface;
            let d = cosine_hemisphere(u);
            if through { Vec3::new(d.x, d.y, -d.z) } else { d }
        };
        if wi.z == 0.0 {
            return None;
        }
        let (f, pdf) = self.eval(wo, wi);
        if pdf <= 0.0 || f == Vec3::ZERO {
            return None;
        }
        Some(BsdfSample {
            wi,
            // `eval` already carries the factor for not choosing glass, in both terms.
            weight: f / pdf,
            pdf,
            delta: false,
            refracted: false,
            entered: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::Sampler;

    fn surface() -> Bsdf {
        Bsdf {
            base: Vec3::splat(0.8),
            alpha: 0.25,
            metallic: 0.0,
            transmission: 0.0,
            eta: 1.45,
            subsurface: 0.0,
            f0: 0.04,
            ..Bsdf::default()
        }
    }

    #[test]
    fn coat_and_sheen_agree_between_sampling_and_evaluation() {
        for (coat, sheen, deep) in [
            (1.0, 0.0, false),
            (0.35, 0.0, true),
            (0.0, 0.6, false),
            (0.5, 0.4, false),
        ] {
            let bsdf = Bsdf {
                coat,
                coat_alpha: 0.15,
                sheen,
                deep,
                ..surface()
            };
            for wo in [Vec3::Z, Vec3::new(0.9, 0.0, 0.436).normalize()] {
                // What goes into the solid is counted as light that comes back.
                let mut entered = 0.0;
                for i in 0..40_000 {
                    let mut s = Sampler::new(3, 1, i);
                    if let Some(x) = bsdf.sample(wo, s.next2(), s.next1()).filter(|x| x.entered) {
                        entered += x.weight.x / 40_000.0;
                    }
                }
                let (sampled, uniform, pdf) = albedo(&bsdf, wo);
                assert!(
                    (sampled.x - entered - uniform.x).abs() < 0.03,
                    "{coat} {sheen}: {sampled} against {uniform}"
                );
                assert!(pdf < 1.02, "density adds up to {pdf}");
                assert!(sampled.x < 1.05, "{coat} {sheen} {wo}: returns {sampled}");
            }
        }
    }

    /// Fraction of light leaving towards `wo` that the surface returns, estimated two ways.
    fn albedo(bsdf: &Bsdf, wo: Vec3) -> (Vec3, Vec3, f32) {
        let n = 40_000;
        let (mut by_bsdf, mut by_uniform, mut pdf_integral) = (Vec3::ZERO, Vec3::ZERO, 0.0);
        for i in 0..n {
            let mut s = Sampler::new(9, 1, i);
            if let Some(sample) = bsdf.sample(wo, s.next2(), s.next1()) {
                by_bsdf += sample.weight / n as f32;
            }
            // Uniform over the sphere.
            let [a, b] = s.next2();
            let z = 1.0 - 2.0 * a;
            let r = (1.0 - z * z).max(0.0).sqrt();
            let wi = Vec3::new(r * cos(TAU * b), r * sin(TAU * b), z);
            let (f, pdf) = bsdf.eval(wo, wi);
            by_uniform += f * (4.0 * PI) / n as f32;
            pdf_integral += pdf * (4.0 * PI) / n as f32;
        }
        (by_bsdf, by_uniform, pdf_integral)
    }

    #[test]
    fn sampling_agrees_with_evaluation_and_conserves_energy() {
        let wo = Vec3::new(0.5, 0.2, 0.7).normalize();
        let cases = [
            surface(),
            Bsdf {
                alpha: 0.6,
                metallic: 1.0,
                base: Vec3::new(1.0, 0.8, 0.4),
                ..surface()
            },
            Bsdf {
                subsurface: 0.5,
                subsurface_color: Vec3::new(0.6, 1.0, 0.3),
                ..surface()
            },
            Bsdf {
                alpha: 0.04,
                ..surface()
            },
        ];
        for bsdf in cases {
            let (a, b, pdf) = albedo(&bsdf, wo);
            assert!((a - b).abs().max_element() < 0.03, "{bsdf:?}: {a} vs {b}");
            // Rough lobes send part of their samples below the surface; those are lost.
            assert!(
                pdf < 1.03 && pdf > if bsdf.alpha > 0.5 { 0.7 } else { 0.95 },
                "{bsdf:?}: the density integrates to {pdf}"
            );
            assert!(a.max_element() <= 1.0, "{bsdf:?} reflects {a}");
        }
    }

    #[test]
    fn a_surface_without_gloss_is_lambertian() {
        let bsdf = Bsdf {
            f0: 0.0,
            base: Vec3::ONE,
            ..surface()
        };
        let wo = Vec3::new(0.0, 0.6, 0.8);
        let (f, pdf) = bsdf.eval(wo, Vec3::new(0.6, 0.0, 0.8));
        assert!((f.x - 0.8 / PI).abs() < 1e-6 && (pdf - 0.8 / PI).abs() < 1e-6);
        for i in 0..100 {
            let mut s = Sampler::new(2, 3, i);
            let sample = bsdf.sample(wo, s.next2(), s.next1()).unwrap();
            assert!((sample.weight - Vec3::ONE).abs().max_element() < 1e-4);
        }
    }

    #[test]
    fn glass_reflects_and_refracts_by_fresnel() {
        assert!((fresnel_dielectric(1.0, 1.5) - 0.04).abs() < 1e-4);
        assert_eq!(fresnel_dielectric(0.2, 1.0 / 1.5), 1.0, "total internal reflection");
        let glass = Bsdf {
            transmission: 1.0,
            alpha: 0.0,
            eta: 1.5,
            base: Vec3::ONE,
            ..surface()
        };
        let wo = Vec3::new(0.6, 0.0, 0.8);
        let (mut reflected, n) = (0, 4000);
        for i in 0..n {
            let mut s = Sampler::new(4, 4, i);
            let sample = glass.sample(wo, s.next2(), s.next1()).unwrap();
            assert!(sample.delta);
            if sample.refracted {
                // Snell: sin_t = sin_i / eta.
                assert!((sample.wi.x + 0.4).abs() < 1e-4 && sample.wi.z < 0.0);
            } else {
                assert!((sample.wi - Vec3::new(-0.6, 0.0, 0.8)).length() < 1e-5);
                reflected += 1;
            }
        }
        let expect = fresnel_dielectric(0.8, 1.5);
        assert!((reflected as f32 / n as f32 - expect).abs() < 0.01);
        assert!(!glass.has_smooth_lobes());
    }
}
