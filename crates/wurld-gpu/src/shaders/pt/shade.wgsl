// Materials and how they scatter light: ports of `Material::sample`,
// `wurld_render::bsdf` and `wurld_render::fibre`. Directions of the BSDF are
// in the shading frame, where the normal is +Z, and point away from the surface.

const M_SHELL: u32 = 1u;
const M_DOUBLE_SIDED: u32 = 2u;
const M_FIBRE: u32 = 4u;
const M_PATTERN: u32 = 8u;
const M_WORLD: u32 = 16u;

struct Pattern {
    base_color: vec3<f32>,
    roughness: f32,
    height: f32,
}

// `Material::sample`: the base colour, roughness and bump height at a point.
fn material_sample(material: u32, object_position: vec3<f32>, world_position: vec3<f32>) -> Pattern {
    let m = BASE2.w + MATERIAL_QUADS * material;
    let m0 = F(m);
    let flags = Q(m + 5u).w;
    if (flags & M_PATTERN) == 0u {
        return Pattern(m0.xyz, m0.w, 0.0);
    }
    let layer = F(m + 8u);
    let t = pattern_eval(select(object_position, world_position, (flags & M_WORLD) != 0u), Q(m + 6u), F(m + 7u));
    return Pattern(mix(m0.xyz, layer.xyz, t), mix(m0.w, layer.w, t), F(m + 9u).x * t);
}

struct Bsdf {
    base: vec3<f32>,
    // GGX alpha (roughness squared).
    alpha: f32,
    metallic: f32,
    transmission: f32,
    // Index of refraction on the far side over the near side.
    eta: f32,
    subsurface: f32,
    subsurface_color: vec3<f32>,
    // Reflectance at normal incidence of the dielectric coat.
    f0: f32,
    coat: f32,
    coat_alpha: f32,
    sheen: f32,
    sheen_roughness: f32,
    // Light that is not reflected goes into the solid.
    deep: bool,
}

struct Eval {
    f: vec3<f32>,
    pdf: f32,
}

struct BsdfSample {
    ok: bool,
    wi: vec3<f32>,
    weight: vec3<f32>,
    pdf: f32,
    delta: bool,
    refracted: bool,
    entered: bool,
}

fn schlick(f0: vec3<f32>, cos_theta: f32) -> vec3<f32> {
    let m = clamp(1.0 - cos_theta, 0.0, 1.0);
    let m5 = m * m * m * m * m;
    // Grazing reflectance fades out with f0, so a surface without gloss has none at all.
    let f90 = min(max3(f0) * 50.0, 1.0);
    return f0 + (vec3<f32>(f90) - f0) * m5;
}

// Unpolarised Fresnel reflectance of a dielectric. `eta` is transmitted over incident index.
fn fresnel_dielectric(cos_i: f32, eta: f32) -> f32 {
    let sin2_t = (1.0 - cos_i * cos_i) / (eta * eta);
    if sin2_t >= 1.0 {
        return 1.0;
    }
    let cos_t = sqrt(1.0 - sin2_t);
    let rs = (cos_i - eta * cos_t) / (cos_i + eta * cos_t);
    let rp = (eta * cos_i - cos_t) / (eta * cos_i + cos_t);
    return 0.5 * (rs * rs + rp * rp);
}

fn ggx_d(h: vec3<f32>, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = h.z * h.z * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn ggx_lambda(w: vec3<f32>, alpha: f32) -> f32 {
    let cos2 = w.z * w.z;
    if cos2 <= 0.0 {
        return BIG;
    }
    let tan2 = max(1.0 - cos2, 0.0) / cos2;
    return 0.5 * (sqrt(1.0 + alpha * alpha * tan2) - 1.0);
}

// A microfacet normal visible from `wo` (Heitz 2018).
fn sample_vndf(wo: vec3<f32>, alpha: f32, u: vec2<f32>) -> vec3<f32> {
    let vh = normalize(vec3<f32>(alpha * wo.x, alpha * wo.y, wo.z));
    let len2 = vh.x * vh.x + vh.y * vh.y;
    var t1 = vec3<f32>(1.0, 0.0, 0.0);
    if len2 > 1e-12 {
        t1 = vec3<f32>(-vh.y, vh.x, 0.0) / sqrt(len2);
    }
    let t2 = cross(vh, t1);
    let r = sqrt(u.x);
    let phi = TAU * u.y;
    let a = r * cos(phi);
    var b = r * sin(phi);
    let s = 0.5 * (1.0 + vh.z);
    b = (1.0 - s) * sqrt(max(1.0 - a * a, 0.0)) + s * b;
    let nh = t1 * a + t2 * b + vh * sqrt(max(1.0 - a * a - b * b, 0.0));
    return normalize(vec3<f32>(alpha * nh.x, alpha * nh.y, max(nh.z, 1e-6)));
}

fn cosine_hemisphere(u: vec2<f32>) -> vec3<f32> {
    let r = sqrt(u.x);
    let phi = TAU * u.y;
    return vec3<f32>(r * cos(phi), r * sin(phi), sqrt(max(1.0 - u.x, 0.0)));
}

// GGX reflection without its Fresnel factor, times the cosine, and its sampling density.
fn gloss(wo: vec3<f32>, wi: vec3<f32>, h: vec3<f32>, alpha: f32) -> vec2<f32> {
    let d = ggx_d(h, alpha);
    let lo = ggx_lambda(wo, alpha);
    let li = ggx_lambda(wi, alpha);
    return vec2<f32>(d / (1.0 + lo + li) / (4.0 * wo.z), d / (1.0 + lo) / (4.0 * wo.z));
}

// The cloth lobe of Estevez and Kulla 2017 with the visibility of Neubelt and Pettineo 2013, times the cosine.
fn fuzz(wo: vec3<f32>, wi: vec3<f32>, h: vec3<f32>, roughness: f32) -> f32 {
    let inv = 1.0 / max(roughness * roughness, 0.01);
    let d = (2.0 + inv) * pow(max(1.0 - h.z * h.z, 0.0), inv * 0.5) / TAU;
    return d * wi.z / max(4.0 * (wi.z + wo.z - wi.z * wo.z), 1e-4);
}

fn coat_share(b: Bsdf, cos_o: f32) -> f32 {
    if b.coat > 0.0 {
        return b.coat * schlick(vec3<f32>(b.f0), cos_o).x;
    }
    return 0.0;
}

fn coat_probability(b: Bsdf, cos_o: f32) -> f32 {
    if b.coat > 0.0 {
        return min(coat_share(b, cos_o) * 1.5 + 0.05, 0.6);
    }
    return 0.0;
}

fn bsdf_f0(b: Bsdf) -> vec3<f32> {
    return mix(vec3<f32>(b.f0), b.base, b.metallic);
}

// Probability of the specular lobe among the two smooth lobes.
fn specular_probability(b: Bsdf, wo: vec3<f32>) -> f32 {
    let spec = luminance(schlick(bsdf_f0(b), wo.z));
    let diffuse = (1.0 - b.metallic) * luminance(b.base) * (1.0 - b.f0);
    if b.deep {
        return min(spec * 1.5 + 0.12, 0.7);
    } else if spec <= 0.0 {
        return 0.0;
    } else if diffuse <= 0.0 {
        return 1.0;
    }
    return clamp(spec / (spec + diffuse), 0.1, 0.9);
}

// BSDF times the cosine of `wi`, and the density of sampling `wi`, for the
// lobes that are not mirror-like. `wo.z` must be positive.
fn bsdf_eval(b: Bsdf, wo: vec3<f32>, wi: vec3<f32>) -> Eval {
    let scale = 1.0 - (1.0 - b.metallic) * b.transmission;
    if scale <= 0.0 || wo.z <= 0.0 || wi.z == 0.0 {
        return Eval(vec3<f32>(0.0), 0.0);
    }
    let p_spec = specular_probability(b, wo);
    let diffuse = (1.0 - b.metallic) * (1.0 - schlick(vec3<f32>(b.f0), wo.z).x);
    let cos_i = abs(wi.z);
    if wi.z < 0.0 {
        if b.deep {
            return Eval(vec3<f32>(0.0), 0.0);
        }
        let through = b.base * b.subsurface_color * (diffuse * b.subsurface * cos_i / PI);
        let under = 1.0 - coat_probability(b, wo.z);
        return Eval(through * scale * (1.0 - coat_share(b, wo.z)), scale * under * (1.0 - p_spec) * b.subsurface * cos_i / PI);
    }
    var f = vec3<f32>(0.0);
    var pdf = 0.0;
    if !b.deep {
        f = b.base * (diffuse * (1.0 - b.subsurface) * cos_i / PI);
        pdf = (1.0 - p_spec) * (1.0 - b.subsurface) * cos_i / PI;
    }
    let h = normalize(wo + wi);
    if p_spec > 0.0 {
        let g = gloss(wo, wi, h, b.alpha);
        f += schlick(bsdf_f0(b), dot(wo, h)) * g.x;
        pdf += p_spec * g.y;
    }
    if b.sheen > 0.0 {
        f += vec3<f32>(b.sheen * fuzz(wo, wi, h, b.sheen_roughness));
    }
    if b.coat > 0.0 {
        let g = gloss(wo, wi, h, b.coat_alpha);
        let p_coat = coat_probability(b, wo.z);
        f = f * (1.0 - coat_share(b, wo.z)) + vec3<f32>(coat_share(b, dot(wo, h)) * g.x);
        pdf = pdf * (1.0 - p_coat) + p_coat * g.y;
    }
    return Eval(f * scale, pdf * scale);
}

fn g2_over_g1(wo: vec3<f32>, wi: vec3<f32>, alpha: f32) -> f32 {
    return (1.0 + ggx_lambda(wo, alpha)) / (1.0 + ggx_lambda(wo, alpha) + ggx_lambda(wi, alpha));
}

// Picks an incoming direction. `pick0` chooses the lobe.
fn bsdf_sample(b: Bsdf, wo: vec3<f32>, u: vec2<f32>, pick0: f32) -> BsdfSample {
    var s: BsdfSample;
    s.ok = false;
    s.pdf = 0.0;
    s.delta = false;
    s.refracted = false;
    s.entered = false;
    if wo.z <= 0.0 {
        return s;
    }
    var pick = pick0;
    let glass = (1.0 - b.metallic) * b.transmission;
    if pick < glass {
        pick /= glass;
        var h = vec3<f32>(0.0, 0.0, 1.0);
        if b.alpha > 0.003 {
            h = sample_vndf(wo, b.alpha, u);
        }
        let cos_o = dot(wo, h);
        let reflectance = fresnel_dielectric(cos_o, b.eta);
        s.delta = true;
        if pick < reflectance {
            s.wi = h * (2.0 * cos_o) - wo;
            s.ok = s.wi.z > 0.0;
            // Shadowing of the microfacets; with visible-normal sampling the weight is G2 / G1.
            s.weight = vec3<f32>(g2_over_g1(wo, s.wi, b.alpha));
            return s;
        }
        let sin2_t = (1.0 - cos_o * cos_o) / (b.eta * b.eta);
        let cos_t = sqrt(max(1.0 - sin2_t, 0.0));
        s.wi = normalize(h * (cos_o / b.eta - cos_t) - wo / b.eta);
        s.ok = s.wi.z < 0.0;
        // Half the tint on the way in and half on the way out.
        s.weight = sqrt(b.base) * g2_over_g1(wo, s.wi, b.alpha);
        s.refracted = true;
        return s;
    }
    pick = (pick - glass) / (1.0 - glass);
    let p_spec = specular_probability(b, wo);
    let p_coat = coat_probability(b, wo.z);
    let coated = pick < p_coat;
    if !coated {
        pick = (pick - p_coat) / (1.0 - p_coat);
    }
    if b.deep && !coated && pick >= p_spec {
        let into = (1.0 - coat_share(b, wo.z)) * (1.0 - schlick(bsdf_f0(b), wo.z).x);
        s.ok = true;
        s.wi = vec3<f32>(0.0, 0.0, -1.0);
        s.weight = vec3<f32>(into / ((1.0 - p_coat) * (1.0 - p_spec) * (1.0 - glass)));
        s.entered = true;
        return s;
    }
    var wi: vec3<f32>;
    if coated {
        let h = sample_vndf(wo, b.coat_alpha, u);
        wi = h * (2.0 * dot(wo, h)) - wo;
    } else if pick < p_spec {
        let h = sample_vndf(wo, b.alpha, u);
        wi = h * (2.0 * dot(wo, h)) - wo;
    } else {
        let through = (pick - p_spec) / (1.0 - p_spec) < b.subsurface;
        wi = cosine_hemisphere(u);
        if through {
            wi.z = -wi.z;
        }
    }
    if wi.z == 0.0 {
        return s;
    }
    let e = bsdf_eval(b, wo, wi);
    if e.pdf <= 0.0 || is_zero(e.f) {
        return s;
    }
    s.ok = true;
    s.wi = wi;
    // `eval` already carries the factor for not choosing glass, in both terms.
    s.weight = e.f / e.pdf;
    s.pdf = e.pdf;
    return s;
}

// Hair: the model of Chiang et al. 2016 (`wurld_render::fibre`). A fibre reflects light
// off its surface (R), passes it straight through (TT), and passes it through after one
// bounce inside (TRT); a last lobe holds everything after that.

const FIBRE_IOR: f32 = 1.55;

struct Fibre {
    tangent: vec3<f32>,
    across: vec3<f32>,
    side: vec3<f32>,
    h: f32,
    gamma_t: f32,
    sin_o: f32,
    cos_o: f32,
    ap: array<vec3<f32>, 4>,
    v: array<f32, 4>,
    s: f32,
    // Sine and cosine of the scale tilt for the first three lobes.
    tilt: array<vec2<f32>, 3>,
}

fn safe_sqrt(x: f32) -> f32 {
    return sqrt(max(x, 0.0));
}

fn safe_asin(x: f32) -> f32 {
    let c = clamp(x, -1.0, 1.0);
    return atan2(c, safe_sqrt(1.0 - c * c));
}

fn bessel_i0(x: f32) -> f32 {
    var sum = 1.0;
    var term = 1.0;
    let q = x * x * 0.25;
    for (var i = 1; i < 10; i++) {
        term *= q / f32(i * i);
        sum += term;
    }
    return sum;
}

fn ln_i0(x: f32) -> f32 {
    if x > 12.0 {
        return x + 0.5 * (-log(TAU) + log(1.0 / x) + 1.0 / (8.0 * x));
    }
    return log(bessel_i0(x));
}

// The spread of a lobe along the fibre.
fn fibre_along(sin_i: f32, cos_i: f32, sin_o: f32, cos_o: f32, v: f32) -> f32 {
    let a = cos_i * cos_o / v;
    let b = sin_i * sin_o / v;
    if v <= 0.1 {
        return exp(ln_i0(a) - b - 1.0 / v + LN_2 + log(1.0 / (2.0 * v)));
    }
    let sinh_v = 0.5 * (exp(1.0 / v) - exp(-1.0 / v));
    return exp(-b) * bessel_i0(a) / (sinh_v * 2.0 * v);
}

fn logistic(x: f32, s: f32) -> f32 {
    let e = exp(-abs(x) / s);
    return e / (s * (1.0 + e) * (1.0 + e));
}

fn logistic_cdf(x: f32, s: f32) -> f32 {
    return 1.0 / (1.0 + exp(-x / s));
}

fn fibre_turn(p: u32, gamma_o: f32, gamma_t: f32) -> f32 {
    return 2.0 * f32(p) * gamma_t - 2.0 * gamma_o + f32(p) * PI;
}

// The spread of a lobe around the fibre.
fn fibre_around(phi: f32, p: u32, s: f32, gamma_o: f32, gamma_t: f32) -> f32 {
    var d = phi - fibre_turn(p, gamma_o, gamma_t);
    d -= floor(d / TAU + 0.5) * TAU;
    return logistic(d, s) / (logistic_cdf(PI, s) - logistic_cdf(-PI, s));
}

fn fibre_new(material: u32, tint: vec3<f32>, tangent: vec3<f32>, normal: vec3<f32>, wo: vec3<f32>) -> Fibre {
    let m = BASE2.w + MATERIAL_QUADS * material;
    let m9 = F(m + 9u);
    let m10 = F(m + 10u);
    let melanin = m9.y;
    let redness = m9.z;
    var fb: Fibre;
    fb.tangent = tangent;
    fb.sin_o = clamp(dot(wo, tangent), -1.0, 1.0);
    fb.cos_o = safe_sqrt(1.0 - fb.sin_o * fb.sin_o);
    fb.across = normalize_or(wo - tangent * fb.sin_o, basis(tangent).b);
    fb.side = cross(tangent, fb.across);
    fb.h = clamp(dot(normal, fb.side), -0.999, 0.999);
    let etap = safe_sqrt(FIBRE_IOR * FIBRE_IOR - fb.sin_o * fb.sin_o) / max(fb.cos_o, 1e-4);
    fb.gamma_t = safe_asin(fb.h / etap);
    let cos_t = safe_sqrt(1.0 - (fb.sin_o / FIBRE_IOR) * (fb.sin_o / FIBRE_IOR));
    // What the pigment and the dye take from light crossing the fibre once.
    let amount = -log(max(1.0 - melanin, 0.0001));
    let pigment = vec3<f32>(0.419, 0.697, 1.37) * (amount * (1.0 - redness)) + vec3<f32>(0.187, 0.4, 1.05) * (amount * redness);
    let bn0 = m10.x;
    let bn2 = bn0 * bn0;
    let k = 5.969 - 0.215 * bn0 + 2.532 * bn2 - 10.73 * bn2 * bn0 + 5.574 * bn2 * bn2 + 0.245 * bn2 * bn2 * bn0;
    let ls = log(clamp(tint, vec3<f32>(0.002), vec3<f32>(1.0))) / k;
    let absorb = (pigment + ls * ls) * (2.0 * cos(fb.gamma_t) / max(cos_t, 1e-4));
    let t = exp(-absorb);
    let fr = fresnel_dielectric(fb.cos_o * safe_sqrt(1.0 - fb.h * fb.h), FIBRE_IOR);
    let tt = t * (1.0 - fr) * (1.0 - fr);
    let trt = tt * t * fr;
    fb.ap[0] = vec3<f32>(fr * clamp(m10.z, 0.0, 1.0));
    fb.ap[1] = tt;
    fb.ap[2] = trt;
    fb.ap[3] = trt * fr * t / (vec3<f32>(1.0) - t * fr);
    let bm = clamp(m9.w, 0.02, 1.0);
    let v_root = 0.726 * bm + 0.812 * bm * bm + 3.7 * pow(bm, 20.0);
    let v0 = v_root * v_root;
    fb.v[0] = v0;
    fb.v[1] = 0.25 * v0;
    fb.v[2] = 4.0 * v0;
    fb.v[3] = 4.0 * v0;
    let bn = clamp(bn0, 0.02, 1.0);
    fb.s = sqrt(PI / 8.0) * (0.265 * bn + 1.194 * bn * bn + 5.372 * pow(bn, 22.0));
    let a = radians(m10.y);
    fb.tilt[0] = vec2<f32>(sin(a * 2.0), cos(a * 2.0));
    fb.tilt[1] = vec2<f32>(sin(-a), cos(-a));
    fb.tilt[2] = vec2<f32>(sin(a * -4.0), cos(a * -4.0));
    return fb;
}

// The outgoing direction as lobe `p` sees it: (sine, cosine).
fn fibre_tilted(fb: Fibre, p: u32) -> vec2<f32> {
    if p < 3u {
        let t = fb.tilt[p];
        return vec2<f32>(fb.sin_o * t.y - fb.cos_o * t.x, abs(fb.cos_o * t.y + fb.sin_o * t.x));
    }
    return vec2<f32>(fb.sin_o, fb.cos_o);
}

fn fibre_chances(fb: Fibre) -> vec4<f32> {
    let y = vec4<f32>(luminance(fb.ap[0]), luminance(fb.ap[1]), luminance(fb.ap[2]), luminance(fb.ap[3])) + vec4<f32>(1e-5);
    return y / (y.x + y.y + y.z + y.w);
}

// Scattering towards `wi` and the density with which `fibre_sample` picks it.
fn fibre_eval(fb: Fibre, wi: vec3<f32>) -> Eval {
    let sin_i = clamp(dot(wi, fb.tangent), -1.0, 1.0);
    let cos_i = safe_sqrt(1.0 - sin_i * sin_i);
    let phi = -atan2(dot(wi, fb.side), dot(wi, fb.across));
    let gamma_o = safe_asin(fb.h);
    let chance = fibre_chances(fb);
    var f = vec3<f32>(0.0);
    var pdf = 0.0;
    for (var p = 0u; p < 4u; p++) {
        let tilted = fibre_tilted(fb, p);
        let m = fibre_along(sin_i, cos_i, tilted.x, tilted.y, fb.v[p]);
        var n = 1.0 / TAU;
        if p < 3u {
            n = fibre_around(phi, p, fb.s, gamma_o, fb.gamma_t);
        }
        f += fb.ap[p] * (m * n);
        pdf += chance[p] * m * n;
    }
    return Eval(f, pdf);
}

// A direction for the path to continue in; `fibre_eval` gives its value and density.
fn fibre_sample(fb: Fibre, pick: f32, u: f32, w: vec2<f32>) -> vec3<f32> {
    let chance = fibre_chances(fb);
    var p = 0u;
    var left = pick;
    while p < 3u && left >= chance[p] {
        left -= chance[p];
        p++;
    }
    let tilted = fibre_tilted(fb, p);
    let v = fb.v[p];
    let u0 = max(u, 1e-5);
    let cos_t = 1.0 + v * log(u0 + (1.0 - u0) * exp(-2.0 / v));
    let sin_t = safe_sqrt(1.0 - cos_t * cos_t);
    let sin_i = clamp(-cos_t * tilted.x + sin_t * cos(TAU * w.x) * tilted.y, -1.0, 1.0);
    let cos_i = safe_sqrt(1.0 - sin_i * sin_i);
    var phi = TAU * w.y;
    if p < 3u {
        let a = logistic_cdf(-PI, fb.s);
        let b = logistic_cdf(PI, fb.s);
        let x = -fb.s * log(1.0 / (a + clamp(w.y, 1e-5, 1.0 - 1e-5) * (b - a)) - 1.0);
        phi = fibre_turn(p, safe_asin(fb.h), fb.gamma_t) + clamp(x, -PI, PI);
    }
    return fb.tangent * sin_i + (fb.across * cos(phi) - fb.side * sin(phi)) * cos_i;
}

// Skin: the medium of `wurld_render::skin` (Chiang, Kutz and Burley 2016).
struct Skin {
    albedo: vec3<f32>,
    extinction: vec3<f32>,
}

fn skin_medium(color: vec3<f32>, radius: vec3<f32>) -> Skin {
    let a = clamp(color, vec3<f32>(0.001), vec3<f32>(0.999));
    let albedo = vec3<f32>(1.0) - exp(a * -5.09406 + a * a * 2.61188 - a * a * a * 4.31805);
    let s = vec3<f32>(1.9) - a + (a - 0.8) * (a - 0.8) * 3.5;
    return Skin(albedo, vec3<f32>(1.0) / (max(radius, vec3<f32>(1e-6)) * s));
}
