// Hash noise and procedural patterns. A port of `wurld_core::noise` and
// `wurld_core::Pattern::eval`; `tests/pattern.rs` compares the two.

fn mix32(v: u32) -> u32 {
    var x = v;
    x ^= x >> 16u;
    x *= 0x7FEB352Du;
    x ^= x >> 15u;
    x *= 0x846CA68Bu;
    x ^= x >> 16u;
    return x;
}

fn hash_coords(seed: u32, x: i32, y: i32, z: i32) -> u32 {
    var h = mix32(seed ^ 0x9E3779B9u);
    h = mix32(h ^ (bitcast<u32>(x) * 0x85EBCA6Bu));
    h = mix32(h ^ (bitcast<u32>(y) * 0xC2B2AE35u));
    return mix32(h ^ (bitcast<u32>(z) * 0x27D4EB2Fu));
}

fn unit_f32(bits: u32) -> f32 {
    return f32(bits >> 8u) * (1.0 / 16777216.0);
}

fn fade3(t: vec3<f32>) -> vec3<f32> {
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

fn value3(p: vec3<f32>, seed: u32) -> f32 {
    let f = floor(p);
    let i = vec3<i32>(f);
    let u = fade3(p - f);
    let a = unit_f32(hash_coords(seed, i.x, i.y, i.z));
    let b = unit_f32(hash_coords(seed, i.x + 1, i.y, i.z));
    let c = unit_f32(hash_coords(seed, i.x, i.y + 1, i.z));
    let d = unit_f32(hash_coords(seed, i.x + 1, i.y + 1, i.z));
    let e = unit_f32(hash_coords(seed, i.x, i.y, i.z + 1));
    let g = unit_f32(hash_coords(seed, i.x + 1, i.y, i.z + 1));
    let h = unit_f32(hash_coords(seed, i.x, i.y + 1, i.z + 1));
    let k = unit_f32(hash_coords(seed, i.x + 1, i.y + 1, i.z + 1));
    return mix(mix(mix(a, b, u.x), mix(c, d, u.x), u.y), mix(mix(e, g, u.x), mix(h, k, u.x), u.y), u.z);
}

fn grad3(seed: u32, i: vec3<i32>, d: vec3<f32>) -> f32 {
    let h = (hash_coords(seed, i.x, i.y, i.z) >> 16u) % 12u;
    // The 12 gradients are four sign pairs on each of XY, XZ and YZ.
    let a = select(d.x, d.y, h >= 8u);
    let b = select(d.y, d.z, h >= 4u);
    return select(a, -a, (h & 1u) != 0u) + select(b, -b, (h & 2u) != 0u);
}

fn perlin3(p: vec3<f32>, seed: u32) -> f32 {
    let f = floor(p);
    let i = vec3<i32>(f);
    let t = p - f;
    let u = fade3(t);
    let a = grad3(seed, i, t);
    let b = grad3(seed, i + vec3<i32>(1, 0, 0), t - vec3<f32>(1.0, 0.0, 0.0));
    let c = grad3(seed, i + vec3<i32>(0, 1, 0), t - vec3<f32>(0.0, 1.0, 0.0));
    let d = grad3(seed, i + vec3<i32>(1, 1, 0), t - vec3<f32>(1.0, 1.0, 0.0));
    let e = grad3(seed, i + vec3<i32>(0, 0, 1), t - vec3<f32>(0.0, 0.0, 1.0));
    let g = grad3(seed, i + vec3<i32>(1, 0, 1), t - vec3<f32>(1.0, 0.0, 1.0));
    let h = grad3(seed, i + vec3<i32>(0, 1, 1), t - vec3<f32>(0.0, 1.0, 1.0));
    let k = grad3(seed, i + vec3<i32>(1, 1, 1), t - vec3<f32>(1.0, 1.0, 1.0));
    return mix(mix(mix(a, b, u.x), mix(c, d, u.x), u.y), mix(mix(e, g, u.x), mix(h, k, u.x), u.y), u.z);
}

fn grad2(seed: u32, x: i32, y: i32) -> vec2<f32> {
    let h = hash_coords(seed, x, y, 0) >> 29u;
    let s = 0.70710677;
    switch h {
        case 0u { return vec2<f32>(1.0, 0.0); }
        case 1u { return vec2<f32>(-1.0, 0.0); }
        case 2u { return vec2<f32>(0.0, 1.0); }
        case 3u { return vec2<f32>(0.0, -1.0); }
        case 4u { return vec2<f32>(s, s); }
        case 5u { return vec2<f32>(-s, s); }
        case 6u { return vec2<f32>(s, -s); }
        default { return vec2<f32>(-s, -s); }
    }
}

fn simplex_corner(d: vec2<f32>, seed: u32, x: i32, y: i32) -> f32 {
    let t = 0.5 - dot(d, d);
    if t < 0.0 {
        return 0.0;
    }
    return t * t * t * t * dot(grad2(seed, x, y), d);
}

fn simplex2(p: vec2<f32>, seed: u32) -> f32 {
    let F2 = 0.36602542;
    let G2 = 0.21132487;
    let s = (p.x + p.y) * F2;
    let fi = floor(p.x + s);
    let fj = floor(p.y + s);
    let t = (fi + fj) * G2;
    let d0 = vec2<f32>(p.x - (fi - t), p.y - (fj - t));
    var o = vec2<i32>(0, 1);
    if d0.x > d0.y {
        o = vec2<i32>(1, 0);
    }
    let d1 = d0 - vec2<f32>(o) + G2;
    let d2 = d0 - 1.0 + 2.0 * G2;
    let i = i32(fi);
    let j = i32(fj);
    return 70.0 * (simplex_corner(d0, seed, i, j) + simplex_corner(d1, seed, i + o.x, j + o.y) + simplex_corner(d2, seed, i + 1, j + 1));
}

fn worley3(p: vec3<f32>, seed: u32) -> f32 {
    let base = vec3<i32>(floor(p));
    var best = 3.4e38;
    // Share the prefix of hash_coords across each slab and row of the neighbourhood.
    let start = mix32(seed ^ 0x9E3779B9u);
    for (var dx = -1; dx <= 1; dx++) {
        let hx = mix32(start ^ (bitcast<u32>(base.x + dx) * 0x85EBCA6Bu));
        for (var dy = -1; dy <= 1; dy++) {
            let hxy = mix32(hx ^ (bitcast<u32>(base.y + dy) * 0xC2B2AE35u));
            for (var dz = -1; dz <= 1; dz++) {
                let c = base + vec3<i32>(dx, dy, dz);
                let h = mix32(hxy ^ (bitcast<u32>(c.z) * 0x27D4EB2Fu));
                let h2 = ((h << 13u) | (h >> 19u)) * 0x9E3779B9u;
                let h3 = ((h2 << 13u) | (h2 >> 19u)) * 0x85EBCA6Bu;
                let q = vec3<f32>(c) + vec3<f32>(unit_f32(h), unit_f32(h2), unit_f32(h3));
                let d = q - p;
                best = min(best, dot(d, d));
            }
        }
    }
    return sqrt(best);
}

// Means of the single-octave functions, measured over 30 000 uniform positions.
// Ridging changes the mean. Fading all of them to 0.5 makes receding surfaces change colour.
fn noise_mean(kind: u32, ridged: bool) -> f32 {
    if !ridged { return select(0.5, 0.521, kind == 3u); }
    switch kind {
        case 1u { return 0.780; }
        case 3u { return 0.718; }
        default { return 0.670; }
    }
}

// Fade octaves into their mean as they become smaller than a pixel. They still count
// towards the total amplitude, so the visible octaves keep their authored contrast.
fn noise_filtered(pos: vec3<f32>, kind: u32, seed: u32, frequency: f32, octaves: u32, lacunarity: f32, gain: f32, ridged: bool, footprint: f32) -> f32 {
    var p = pos * frequency;
    var span = footprint * abs(frequency);
    let mean = noise_mean(kind, ridged);
    var sum = 0.0;
    var amplitude = 1.0;
    var total = 0.0;
    let count = max(octaves, 1u);
    for (var octave = 0u; octave < count; octave++) {
        var n = mean;
        if span < 1.0 {
            let s = seed + octave * 0x9E3779B9u;
            switch kind {
                case 0u { n = value3(p, s); }
                case 2u { n = simplex2(p.xz, s) * 0.5 + 0.5; }
                case 3u { n = min(worley3(p, s), 1.0); }
                default { n = perlin3(p, s) * 0.5 + 0.5; }
            }
            if ridged {
                n = 1.0 - abs(2.0 * n - 1.0);
            }
            n = mix(n, mean, smooth01(0.25, 1.0, span));
        }
        sum += amplitude * n;
        total += amplitude;
        amplitude *= gain;
        p *= lacunarity;
        span *= abs(lacunarity);
    }
    return sum / total;
}

// `NoiseSpec::sample` is a point evaluation. The path tracer and pattern probes use it.
fn noise_sample(pos: vec3<f32>, kind: u32, seed: u32, frequency: f32, octaves: u32, lacunarity: f32, gain: f32, ridged: bool) -> f32 {
    return noise_filtered(pos, kind, seed, frequency, octaves, lacunarity, gain, ridged, 0.0);
}

fn smooth01(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// Box-filter a periodic pulse in the direction across the bands. Subtracting the
// integral at the pixel edges gives the exact coverage even across a repeat.
fn band_coverage(t: f32, span: f32, duty: f32) -> f32 {
    if span >= 2.0 { return duty; }
    let ends = fract(t) + vec2<f32>(-0.5, 0.5) * span;
    let integral = floor(ends) * duty + min(fract(ends), vec2<f32>(duty));
    let coverage = clamp((integral.y - integral.x) / max(span, 1e-6), 0.0, 1.0);
    return mix(coverage, duty, smooth01(1.0, 2.0, span));
}

fn checker_axis(t: f32, span: f32) -> f32 {
    if span < 1e-4 { return select(-1.0, 1.0, fract(t * 0.5) < 0.5); }
    return 2.0 * band_coverage(t * 0.5, span * 0.5, 0.5) - 1.0;
}

// The authored mortar has a 2 mm ramp on either side. Keep it when resolved,
// then integrate a strip of the same area instead of losing distant joints.
fn course_joint(cell: f32, size: f32, gap: f32, span: f32) -> f32 {
    let edge = (0.5 - abs(fract(cell) - 0.5)) * size;
    let joint = 1.0 - smooth01(0.5 * gap, 0.5 * gap + 0.002, edge);
    if span <= 0.001 { return joint; }
    let duty = clamp((gap + 0.002) / size, 0.0, 1.0);
    let filtered = band_coverage(cell + 0.5 * duty, span / size, duty);
    return mix(joint, filtered, smooth01(0.001, 0.003, span));
}

// A pattern packed by `scene::pack_pattern`. The derivatives are in pattern space,
// passed explicitly so the same code can run in a compute shader.
// pi: kind (0 none, 1 noise, 2 bricks, 3 wood, 4 grain, 5 checker, 6 stripes, 7 tiles, 8 pores), noise kind, seed, octaves | ridged << 8.
// For stripes (kind 6) the second integer holds the bits of the duty.
// pa: noise (frequency, lacunarity, gain) | bricks (size, mortar) | wood (ring, wobble) | grain (scale, stretch) | checker (size) | stripes (direction, width).
fn pattern_filtered(p: vec3<f32>, pi: vec4<u32>, pa: vec4<f32>, dx: vec3<f32>, dy: vec3<f32>) -> f32 {
    let span = abs(dx) + abs(dy);
    let footprint = sqrt(max(dot(dx, dx), dot(dy, dy)));
    switch pi.x {
        case 1u {
            let width = select(footprint, max(length(dx.xz), length(dy.xz)), pi.y == 2u);
            return noise_filtered(p, pi.y, pi.z, pa.x, pi.w & 0xffu, pa.y, pa.z, (pi.w & 0x100u) != 0u, width);
        }
        case 2u {
            let size = pa.xyz;
            let row = floor(p.y / size.y);
            let layer = floor(p.z / size.z);
            let rl = row + layer;
            let shift = 0.5 * (rl - 2.0 * floor(rl / 2.0));
            let cell = vec3<f32>(p.x / size.x + shift, p.y / size.y, p.z / size.z);
            let cells = span / size;
            let last = max(cells.x, max(cells.y, cells.z));
            let edge = (0.5 - abs(fract(cell) - 0.5)) * size;
            let sharp = 1.0 - smooth01(pa.w * 0.5, pa.w * 0.5 + 0.002, min(edge.x, min(edge.y, edge.z)));
            if last <= 0.30 { return sharp; }
            let a = course_joint(cell.x, size.x, pa.w, span.x);
            let b = course_joint(cell.y, size.y, pa.w, span.y);
            let c = course_joint(cell.z, size.z, pa.w, span.z);
            return mix(sharp, max(a, max(b, c)), smooth01(0.30, 0.65, last));
        }
        case 3u {
            let ring = max(pa.x, 1e-4);
            let width = max(length(dx.xz), length(dy.xz)) / ring;
            if width >= 1.0 { return 0.5; }
            let n = noise_filtered(p, 1u, pi.z, 0.6 / ring, 2u, 2.0, 0.5, false, footprint) * 2.0 - 1.0;
            let radius = length(p.xz) + pa.y * pa.x * n;
            let t = radius / ring;
            let f = t - floor(t);
            let growth = smooth01(0.0, 0.8, f) * (1.0 - smooth01(0.8, 1.0, f));
            return mix(growth, 0.5, smooth01(0.15, 1.0, width));
        }
        case 4u {
            let angle = atan2(p.z, p.x) * 0.05;
            let q = vec3<f32>(p.x, p.y / max(pa.y, 1e-4) + angle, p.z);
            let scale = vec3<f32>(1.0, 1.0 / max(pa.y, 1e-4), 1.0);
            let width = max(length(dx * scale), length(dy * scale));
            return noise_filtered(q, 1u, pi.z, 1.0 / max(pa.x, 1e-4), 3u, 2.0, 0.5, false, width);
        }
        case 5u {
            let cell = p / pa.x;
            let w = span / pa.x;
            return 0.5 - 0.5 * checker_axis(cell.x, w.x) * checker_axis(cell.y, w.y) * checker_axis(cell.z, w.z);
        }
        case 6u {
            let t = dot(p, pa.xyz) / max(pa.w, 1e-4);
            let f = t - floor(t);
            let duty = clamp(bitcast<f32>(pi.y), 0.02, 0.98);
            let stripe = smooth01(0.0, 0.05, f) * (1.0 - smooth01(duty, duty + 0.05, f));
            let width = (abs(dot(dx, pa.xyz)) + abs(dot(dy, pa.xyz))) / max(pa.w, 1e-4);
            if width <= 0.025 { return stripe; }
            return mix(stripe, band_coverage(t - 0.025, width, duty), smooth01(0.025, 0.075, width));
        }
        case 7u {
            // Tiles: pi.y holds the bits of the variation, pi.z the seed, pi.w the plane; pa is (size, gap, bond).
            var uv = p.xy;
            var w = span.xy;
            if pi.w == 1u { uv = p.zy; w = span.zy; }
            else if pi.w == 2u { uv = p.xz; w = span.xz; }
            else if pi.w == 3u { uv = p.zx; w = span.zx; }
            let row = floor(uv.y / pa.y);
            let along = uv.x / pa.x + pa.w * row;
            let column = floor(along);
            let a = course_joint(along, pa.x, pa.z, w.x);
            let b = course_joint(uv.y / pa.y, pa.y, pa.z, w.y);
            let cells = max(w.x / pa.x, w.y / pa.y);
            let distant = smooth01(0.2, 1.25, cells);
            let joint = mix(max(a, b), a + b - a * b, distant);
            let grain = unit_f32(hash_coords(pi.z, i32(column), i32(row), 0));
            let tone = bitcast<f32>(pi.y) * mix(grain, 0.5, distant);
            return tone + (1.0 - tone) * joint;
        }
        case 8u {
            let q = p / max(pa.x, 1e-5);
            let width = footprint / max(pa.x, 1e-5);
            var pit = 0.02;
            var fine = 0.0;
            if width < 0.75 {
                let depth = max(0.35 - worley3(q, pi.z), 0.0) * 1.3;
                pit = mix(depth, pit, smooth01(0.1, 0.75, width));
            }
            if width < 0.5 {
                fine = perlin3(q * 2.0, pi.z ^ 1u) * 0.16 * (1.0 - smooth01(0.125, 0.5, width));
            }
            if width < 2.0 {
                fine += perlin3(q * 0.46, pi.z ^ 2u) * 0.3 * (1.0 - smooth01(0.5, 2.0, width));
            }
            return clamp(0.4 + pit - fine, 0.0, 1.0);
        }
        default {
            return 0.0;
        }
    }
}

fn pattern_eval(p: vec3<f32>, pi: vec4<u32>, pa: vec4<f32>) -> f32 {
    return pattern_filtered(p, pi, pa, vec3<f32>(0.0), vec3<f32>(0.0));
}
