//! A small path tracer for judging characters while `wurld-render` is being
//! built. It uses the real shading models from `wurld_render::{fibre, skin}`.
#![allow(clippy::disallowed_methods)]
mod bvh;
mod film;
mod shots;
use bvh::{Bvh, Prim};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::io::Write;
use std::sync::Arc;
use wurld_core::{Geometry, Material, PrimKind, Rng, Vec3};
use wurld_render::{
    fibre::{FibreShade, fresnel},
    skin::{Medium, walk},
};

pub struct Rect {
    pub centre: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub glow: Vec3,
}

pub struct Look {
    pub lights: Vec<Rect>,
    pub env: fn(Vec3) -> Vec3,
    /// What the camera sees behind the character.
    pub backdrop: Box<dyn Fn(Vec3) -> Vec3 + Sync>,
    pub exposure: f32,
}

#[derive(Clone, Copy)]
pub struct View {
    pub from: Vec3,
    pub to: Vec3,
    pub fov: f32,
    pub lens: f32,
    pub focus: f32,
}

struct Stage {
    all: Bvh,
    skin: Bvh,
    normals: Vec<Vec3>,
    colors: Vec<Vec3>,
    rest: Vec<Vec3>,
    materials: Vec<Arc<Material>>,
}

/// Converts geometry in metres to the tracer's centimetres. `next` is the pose at the end of the shutter.
fn stage(geo: &Geometry, next: Option<&Geometry>) -> Stage {
    let p: Vec<Vec3> = geo.positions().iter().map(|p| *p * 100.0).collect();
    let m: Vec<Vec3> = match next {
        Some(n) => n.positions().iter().zip(&p).map(|(n, p)| *n * 100.0 - *p).collect(),
        None => vec![Vec3::ZERO; p.len()],
    };
    let mut names: BTreeMap<String, u16> = BTreeMap::new();
    let mut materials = Vec::new();
    let column = geo.prims().strings("material").unwrap();
    let radius = geo.points().get::<f32>("pscale").unwrap();
    let (mut prims, mut skin) = (Vec::new(), Vec::new());
    for i in 0..geo.num_prims() {
        let name = column.get(i);
        let mat = *names.entry(name.to_owned()).or_insert_with(|| {
            materials.push(geo.materials[name].clone());
            materials.len() as u16 - 1
        });
        let v = geo.prim_points(i);
        let m = &materials[mat as usize];
        if geo.prim_kind(i) == PrimKind::Polyline {
            for w in v.windows(2) {
                let r = 50.0 * (radius[w[0] as usize] + radius[w[1] as usize]);
                prims.push(Prim {
                    v: [w[0], w[1], 0],
                    r,
                    mat,
                    obj: 0,
                });
            }
        } else {
            for k in 1..v.len() - 1 {
                let t = Prim {
                    v: [v[0], v[k], v[k + 1]],
                    r: -1.0,
                    mat,
                    obj: 0,
                };
                prims.push(t);
                if m.scatter_radius.max_element() > 0.0 {
                    skin.push(t);
                }
            }
        }
    }
    let get = |n: &str, fill: Vec3| geo.points().get::<Vec3>(n).map_or(vec![fill; p.len()], |c| c.to_vec());
    Stage {
        normals: get("N", Vec3::Y),
        colors: get("Cd", Vec3::ONE),
        rest: get("rest", Vec3::ZERO),
        all: Bvh::new(p.clone(), m.clone(), prims),
        skin: Bvh::new(p, m, skin),
        materials,
    }
}

struct Surf {
    p: Vec3,
    n: Vec3,
    ng: Vec3,
    color: Vec3,
    rest: Vec3,
    mat: usize,
    tangent: Option<Vec3>,
}

impl Stage {
    fn surface(&self, b: &Bvh, h: &bvh::Hit, o: Vec3, d: Vec3, time: f32) -> Surf {
        let q = &b.prims[h.prim as usize];
        let p = o + d * h.t;
        if q.r >= 0.0 {
            let (a, c) = (b.at(q.v[0], time), b.at(q.v[1], time));
            let axis = (c - a).normalize_or(Vec3::Y);
            let n = (p - a.lerp(c, h.u)).normalize_or(-d);
            let color = self.colors[q.v[0] as usize].lerp(self.colors[q.v[1] as usize], h.u);
            return Surf {
                p,
                n,
                ng: n,
                color,
                rest: Vec3::ZERO,
                mat: q.mat as usize,
                tangent: Some(axis),
            };
        }
        let w = [1.0 - h.u - h.v, h.u, h.v];
        let mix = |c: &[Vec3]| (0..3).map(|i| c[q.v[i] as usize] * w[i]).sum::<Vec3>();
        let [a, e, f] = q.v.map(|v| b.at(v, time));
        let n = mix(&self.normals).normalize_or(Vec3::Y);
        let mut ng = (e - a).cross(f - a).normalize_or(n);
        if ng.dot(n) < 0.0 {
            ng = -ng;
        }
        Surf {
            p,
            n,
            ng,
            color: mix(&self.colors),
            rest: mix(&self.rest),
            mat: q.mat as usize,
            tangent: None,
        }
    }

    fn lit(&self, p: Vec3, to: Vec3, time: f32) -> bool {
        let d = to - p;
        let l = d.length();
        self.all
            .trace(p, d / l, l - 1e-3, time, true, |m| self.materials[m as usize].shell)
            .is_none()
    }
}

fn ggx_d(nh: f32, a: f32) -> f32 {
    let k = nh * nh * (a * a - 1.0) + 1.0;
    a * a / (PI * k * k)
}
fn smith(c: f32, a: f32) -> f32 {
    2.0 * c / (c + (a * a + (1.0 - a * a) * c * c).sqrt())
}
/// Value times cosine, and sampling density, of a rough reflective layer.
fn gloss(n: Vec3, wo: Vec3, wi: Vec3, rough: f32, ior: f32) -> (f32, f32) {
    let (no, ni) = (n.dot(wo), n.dot(wi));
    if no <= 0.0 || ni <= 0.0 {
        return (0.0, 0.0);
    }
    let a = (rough * rough).max(0.001);
    let h = (wo + wi).normalize();
    let d = ggx_d(n.dot(h), a);
    let g1 = smith(no, a);
    (
        fresnel(wo.dot(h), ior) * d * g1 * smith(ni, a) / (4.0 * no),
        g1 * d / (4.0 * no),
    )
}
fn gloss_sample(n: Vec3, wo: Vec3, rough: f32, r: &mut Rng) -> Vec3 {
    let a = (rough * rough).max(0.001);
    let (t, b) = n.any_orthonormal_pair();
    let v = Vec3::new(wo.dot(t) * a, wo.dot(b) * a, wo.dot(n)).normalize();
    let phi = 2.0 * PI * r.f32();
    let z = (1.0 - r.f32()) * (1.0 + v.z) - v.z;
    let s = (1.0 - z * z).max(0.0).sqrt();
    let h = Vec3::new(s * phi.cos(), s * phi.sin(), z) + v;
    let h = Vec3::new(h.x * a, h.y * a, h.z.max(1e-6)).normalize();
    let h = t * h.x + b * h.y + n * h.z;
    h * (2.0 * wo.dot(h)) - wo
}
fn cosine(n: Vec3, r: &mut Rng) -> Vec3 {
    (n + r.on_sphere() * 0.9999).normalize()
}
fn luma(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Pores and fine lines, in centimetres at a rest position.
fn pores(p: Vec3) -> f32 {
    use wurld_core::noise::{perlin3, worley3};
    -0.0032 * (0.35 - worley3(p * 13.0, 91)).max(0.0) * 2.0
        + 0.0016 * perlin3(p * 26.0, 92)
        + 0.003 * perlin3(p * 6.0, 93)
}

struct Tracer<'a> {
    s: &'a Stage,
    look: &'a Look,
}

impl Tracer<'_> {
    /// One light sample: direction, radiance over density, and the density.
    fn light(&self, p: Vec3, time: f32, r: &mut Rng) -> Option<(Vec3, Vec3, f32)> {
        let n = self.look.lights.len();
        if n == 0 {
            return None;
        }
        let l = &self.look.lights[r.below(n as u32) as usize];
        let q = l.centre + l.u * (2.0 * r.f32() - 1.0) + l.v * (2.0 * r.f32() - 1.0);
        let d = q - p;
        let (dist2, wi) = (d.length_squared(), d.normalize());
        let cross = l.u.cross(l.v);
        let area = 4.0 * cross.length();
        let cos = -wi.dot(cross.normalize());
        if cos <= 0.0 {
            return None;
        }
        let pdf = dist2 / (cos * area * n as f32);
        self.s.lit(p, q, time).then(|| (wi, l.glow / pdf, pdf))
    }

    fn light_hit(&self, o: Vec3, d: Vec3, tmax: f32) -> Option<(Vec3, f32)> {
        let n = self.look.lights.len() as f32;
        let mut best: Option<(f32, Vec3, f32)> = None;
        for l in &self.look.lights {
            let c = l.u.cross(l.v);
            let nn = c.normalize();
            let k = d.dot(nn);
            if k >= 0.0 {
                continue;
            }
            let t = (l.centre - o).dot(nn) / k;
            let q = o + d * t - l.centre;
            if t > 0.0
                && t < best.map_or(tmax, |b| b.0)
                && q.dot(l.u).abs() < l.u.length_squared()
                && q.dot(l.v).abs() < l.v.length_squared()
            {
                best = Some((t, l.glow, t * t / (-k * 4.0 * c.length() * n)));
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// Radiance, and the first hit's colour and normal for the denoiser.
    fn path(&self, mut o: Vec3, mut d: Vec3, behind: Vec3, time: f32, r: &mut Rng) -> (Vec3, Vec3, Vec3) {
        let s = self.s;
        let (mut sum, mut through) = (Vec3::ZERO, Vec3::ONE);
        let mut last_pdf = f32::INFINITY;
        let (mut albedo, mut normal) = (Vec3::ZERO, Vec3::ZERO);
        let (mut depth, mut first, mut seen) = (0, true, true);
        for _ in 0..24 {
            let hit = s.all.trace(o, d, 1e6, time, false, |_| false);
            let far = hit.map_or(1e6, |h| h.t);
            // Lights do not show to the camera.
            if !seen {
                if let Some((glow, pdf)) = self.light_hit(o, d, far) {
                    let w = if last_pdf.is_infinite() {
                        1.0
                    } else {
                        last_pdf * last_pdf / (last_pdf * last_pdf + pdf * pdf)
                    };
                    let c = through * glow * w;
                    sum += if depth > 1 { c.min(Vec3::splat(6.0)) } else { c };
                    break;
                }
            }
            let Some(h) = hit else {
                let c = if seen {
                    (self.look.backdrop)(behind)
                } else {
                    (self.look.env)(d)
                };
                if first {
                    albedo = c.min(Vec3::ONE);
                }
                sum += through * c;
                break;
            };
            let x = s.surface(&s.all, &h, o, d, time);
            let m = &*s.materials[x.mat];
            let wo = -d;
            if m.shell {
                let n = if x.n.dot(wo) < 0.0 { -x.n } else { x.n };
                let f = if x.n.dot(wo) < 0.0 {
                    0.0
                } else {
                    fresnel(n.dot(wo), m.ior)
                };
                // Try reflection half the time at first sight, so catchlights are clean.
                let chance = if depth == 0 && f > 0.0 { 0.5 } else { f };
                if r.f32() < chance {
                    through *= f / chance;
                    d = n * (2.0 * n.dot(wo)) - wo;
                    o = x.p + x.ng * 1e-3;
                    last_pdf = f32::INFINITY;
                    seen = false;
                    depth += 1;
                } else {
                    through *= (1.0 - f) / (1.0 - chance);
                    o = x.p + d * 1e-3;
                }
                if depth > 6 {
                    break;
                }
                continue;
            }
            seen = false;
            depth += 1;
            if let Some(f) = m.fibre.as_ref().filter(|_| x.tangent.is_some()) {
                if first {
                    albedo = m.base_color * x.color;
                    normal = x.n;
                    first = false;
                }
                let shade = FibreShade::new(f, x.color, x.tangent.unwrap(), x.n, wo);
                let inside = x.p - x.n * 2e-4;
                if let Some((wi, glow, lp)) = self.light(inside, time, r) {
                    let (v, pdf) = shade.eval(wi);
                    let c = through * v * glow * (lp * lp / (lp * lp + pdf * pdf));
                    sum += if depth > 2 { c.min(Vec3::splat(4.0)) } else { c };
                }
                let (wi, v, pdf) = shade.sample(r.f32(), r.f32(), [r.f32(), r.f32()]);
                if !(pdf > 1e-9) {
                    break;
                }
                through *= v / pdf;
                (o, d, last_pdf) = (inside, wi, pdf);
                if depth > 4 {
                    let keep = through.max_element().min(0.95);
                    if r.f32() >= keep {
                        break;
                    }
                    through /= keep;
                }
                if depth > 14 {
                    break;
                }
                continue;
            }

            let mut n = x.n;
            if n.dot(wo) < 0.0 && x.ng.dot(wo) < 0.0 {
                n = -n;
            }
            let base = m.base_color * x.color;
            if first {
                albedo = base;
                normal = n;
                first = false;
            }
            let solid = m.scatter_radius.max_element() > 0.0 && x.tangent.is_none();
            let mut ns = n;
            if solid && x.rest != Vec3::ZERO && depth == 1 {
                let e = 0.004;
                let h0 = pores(x.rest);
                let g = Vec3::new(
                    pores(x.rest + Vec3::X * e) - h0,
                    pores(x.rest + Vec3::Y * e) - h0,
                    pores(x.rest + Vec3::Z * e) - h0,
                ) / e;
                ns = (n - (g - n * g.dot(n)) * 1.0).normalize();
            }
            if ns.dot(wo) < 0.02 {
                ns = (ns + wo * (0.03 - ns.dot(wo))).normalize();
            }
            // Reflective layers: the surface, and a coat or the skin's oily second lobe.
            let layers = if m.coat > 0.0 {
                [(1.0, m.roughness), (m.coat, m.coat_roughness)]
            } else if solid {
                [(0.75, m.roughness * 1.12), (0.35, m.roughness * 0.62)]
            } else {
                [(1.0, m.roughness), (0.0, 0.5)]
            };
            let f = fresnel(ns.dot(wo), m.ior);
            let under = 1.0 - (f * (layers[0].0 + layers[1].0)).min(0.9);
            let ps = (f * 1.5 + 0.12).min(0.7);
            let second = layers[1].0 / (layers[0].0 + layers[1].0);
            let up = x.p + x.ng * if x.ng.dot(wo) >= 0.0 { 1e-3 } else { -1e-3 };
            let spec = |wi: Vec3| {
                let (a, b) = (
                    gloss(ns, wo, wi, layers[0].1, m.ior),
                    gloss(ns, wo, wi, layers[1].1, m.ior),
                );
                (
                    a.0 * layers[0].0 + b.0 * layers[1].0,
                    a.1 * (1.0 - second) + b.1 * second,
                )
            };
            let deep = solid && depth <= 1;
            let sheen = |wi: Vec3| {
                let c = (1.0 - n.dot(wi).abs()).max(0.0) * (1.0 - n.dot(wo).abs()).max(0.0);
                m.sheen * c * c * 0.6
            };
            if let Some((wi, glow, lp)) = self.light(up, time, r) {
                let (v, pdf) = spec(wi);
                let mut c = Vec3::splat(v);
                let mut pdf = pdf * ps;
                if !deep {
                    let nl = n.dot(wi).max(0.0);
                    c += (base * under + Vec3::splat(sheen(wi))) * nl / PI;
                    pdf += (1.0 - ps) * nl / PI;
                }
                let c = through * c * glow * (lp * lp / (lp * lp + pdf * pdf));
                sum += if depth > 1 { c.min(Vec3::splat(4.0)) } else { c };
            }
            if r.f32() < ps {
                let rough = if r.f32() < second { layers[1].1 } else { layers[0].1 };
                let wi = gloss_sample(ns, wo, rough, r);
                let (v, pdf) = spec(wi);
                if !(pdf > 1e-7) || wi.dot(x.ng) * wo.dot(x.ng) <= 0.0 {
                    break;
                }
                if deep {
                    through *= v / (pdf * ps);
                    last_pdf = pdf * ps;
                } else {
                    let nl = n.dot(wi).max(0.0);
                    let all = pdf * ps + (1.0 - ps) * nl / PI;
                    through *= (Vec3::splat(v) + (base * under + Vec3::splat(sheen(wi))) * nl / PI) / all;
                    last_pdf = all;
                }
                (o, d) = (up, wi);
            } else if deep {
                through *= under / (1.0 - ps);
                let medium = Medium::new(base, m.scatter_radius * 100.0);
                let mat = x.mat as u16;
                let start = x.p - x.ng * 2e-3;
                let out = walk(
                    &medium,
                    start,
                    n,
                    160,
                    || r.f32(),
                    |o, d, far| {
                        s.skin
                            .trace(o, d, far, time, false, |q| q != mat)
                            .map(|h| (h.t, s.surface(&s.skin, &h, o, d, time)))
                    },
                );
                let Some((_, q, w)) = out else { break };
                through *= w;
                let p = q.p + q.ng * 1e-3;
                if let Some((wi, glow, lp)) = self.light(p, time, r) {
                    let pdf = q.n.dot(wi).max(0.0) / PI;
                    sum += through * glow * pdf * (lp * lp / (lp * lp + pdf * pdf));
                }
                (o, d) = (p, cosine(q.n, r));
                last_pdf = (q.n.dot(d).max(0.0) / PI).max(1e-6);
            } else {
                let wi = cosine(n, r);
                let nl = n.dot(wi).max(1e-6);
                let (v, pdf) = spec(wi);
                let all = pdf * ps + (1.0 - ps) * nl / PI;
                through *= (Vec3::splat(v) + (base * under + Vec3::splat(sheen(wi))) * nl / PI) / all;
                (o, d, last_pdf) = (up, wi, all);
            }
            if depth > 2 {
                let keep = through.max_element().min(0.95);
                if r.f32() >= keep {
                    break;
                }
                through /= keep;
            }
            if depth > 7 {
                break;
            }
        }
        (if sum.is_finite() { sum } else { Vec3::ZERO }, albedo, normal)
    }
}

fn film(x: Vec3) -> [u8; 3] {
    // A filmic curve (Narkowicz's fit of ACES) on slightly mixed channels, so highlights go to white.
    let m = Vec3::splat(luma(x));
    let x = x.lerp(m, 0.02) * 0.80;
    let y = (x * (x * 2.51 + 0.03)) / (x * (x * 2.43 + 0.59) + 0.14);
    y.clamp(Vec3::ZERO, Vec3::ONE).to_array().map(|c| {
        let e = if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (e * 255.0 + 0.5) as u8
    })
}

fn pfm(path: &str, w: usize, h: usize, px: &[Vec3]) {
    let mut out = format!("PF\n{w} {h}\n-1.0\n").into_bytes();
    for y in (0..h).rev() {
        for c in &px[y * w..(y + 1) * w] {
            for v in c.to_array() {
                out.extend(v.to_le_bytes());
            }
        }
    }
    std::fs::write(path, out).unwrap();
}

#[allow(clippy::too_many_arguments)]
fn render(stage: &Stage, look: &Look, view: View, w: usize, h: usize, spp: u32, seed: u64, out: &str) {
    let tracer = Tracer { s: stage, look };
    let z = (view.from - view.to).normalize();
    let x = Vec3::Y.cross(z).normalize();
    let y = z.cross(x);
    let k = (view.fov.to_radians() * 0.5).tan();
    let px: Vec<(Vec3, Vec3, Vec3)> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let mut r = Rng::with_stream(seed * 7919 + i as u64, 5);
            let (px, py) = ((i % w) as f32, (i / w) as f32);
            let mut sum = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
            for n in 0..spp {
                // A tent filter two pixels wide.
                let mut tent = || {
                    let u = 2.0 * r.f32();
                    if u < 1.0 {
                        u.sqrt() - 1.0
                    } else {
                        1.0 - (2.0 - u).sqrt()
                    }
                };
                let (jx, jy) = (tent() * 0.9 + 0.5, tent() * 0.9 + 0.5);
                let sx = (2.0 * (px + jx) / w as f32 - 1.0) * k * w as f32 / h as f32;
                let sy = (1.0 - 2.0 * (py + jy) / h as f32) * k;
                let target = view.from + (x * sx + y * sy - z) * view.focus;
                let l = r.in_disc() * view.lens;
                let from = view.from + x * l.x + y * l.y;
                let time = (n as f32 + r.f32()) / spp as f32;
                let (c, a, nn) = tracer.path(
                    from,
                    (target - from).normalize(),
                    (target - view.from).normalize(),
                    time,
                    &mut r,
                );
                sum = (sum.0 + c, sum.1 + a, sum.2 + nn);
            }
            let f = 1.0 / spp as f32;
            (sum.0 * f * look.exposure, sum.1 * f, sum.2 * f)
        })
        .collect();
    let tmp = format!("{out}.tmp");
    let color: Vec<Vec3> = px.iter().map(|p| p.0).collect();
    let mut result = color.clone();
    if let Ok(oidn) = std::env::var("OIDN") {
        pfm(&format!("{tmp}.c.pfm"), w, h, &color);
        pfm(
            &format!("{tmp}.a.pfm"),
            w,
            h,
            &px.iter().map(|p| p.1).collect::<Vec<_>>(),
        );
        pfm(
            &format!("{tmp}.n.pfm"),
            w,
            h,
            &px.iter().map(|p| p.2).collect::<Vec<_>>(),
        );
        let ok = std::process::Command::new(oidn)
            .args([
                "--hdr",
                &format!("{tmp}.c.pfm"),
                "--alb",
                &format!("{tmp}.a.pfm"),
                "--nrm",
                &format!("{tmp}.n.pfm"),
                "-o",
                &format!("{tmp}.o.pfm"),
            ])
            .output()
            .unwrap();
        assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
        let bytes = std::fs::read(format!("{tmp}.o.pfm")).unwrap();
        let data = &bytes[bytes.len() - w * h * 12..];
        for (i, c) in data.chunks_exact(12).enumerate() {
            let v = |k: usize| f32::from_le_bytes(c[k * 4..k * 4 + 4].try_into().unwrap());
            // Leave a little of the grain, as film has.
            let j = (h - 1 - i / w) * w + i % w;
            result[j] = Vec3::new(v(0), v(1), v(2)).lerp(color[j].min(Vec3::splat(8.0)), 0.04);
        }
        for s in ["c", "a", "n", "o"] {
            let _ = std::fs::remove_file(format!("{tmp}.{s}.pfm"));
        }
    }
    let mut file = std::fs::File::create(out).unwrap();
    write!(file, "P6 {w} {h} 255\n").unwrap();
    file.write_all(&result.iter().flat_map(|c| film(*c)).collect::<Vec<u8>>())
        .unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str, d: f32| a.iter().position(|x| x == k).map_or(d, |i| a[i + 1].parse().unwrap());
    let shot = a.get(1).map_or("portrait", |s| s.as_str()).to_owned();
    let out = a.get(2).cloned().unwrap_or("/tmp/look.ppm".into());
    if shot == "group" {
        shots::group(&out, &get)
    } else if shot == "cast" {
        let names: Vec<&str> = a
            .iter()
            .skip_while(|x| *x != "-who")
            .skip(1)
            .map(|s| s.as_str())
            .collect();
        shots::cast(&out, &names, &get)
    } else if shot == "film" {
        film::run(&out, &get)
    } else {
        shots::run(&shot, &out, &get)
    }
}
